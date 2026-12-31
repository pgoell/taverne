//! A reply under way: the provider's events passed on as they arrive, and the
//! chat saved once the reply ends, is stopped or fails. A reader that goes
//! away stops nothing: the reply runs on and lands in the chat all the same.
//!
//! [`ask`] drives all of that from the library rather than from a route, so a
//! script's generation commands ask for a reply the way the route does.

/// Asking for a reply from the library, over a chat the caller names.
pub(in crate::api::routes::chats::reply) mod ask;
/// Where a finished reply lands: the chat, its state and the settings.
mod kept;
/// A generation with no chat behind it.
pub(in crate::api::routes::chats::reply) mod raw;
/// Auto-repair of malformed LLM markup before saving AI replies.
mod repair;

use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use tokio::sync::{Notify, mpsc};
use tracing::warn;

use super::turn::cast::Home;
use super::turn::{Outgoing, Turn};
use super::{CacheBreak, Done, Piece, Shared, Streamed, Used};
use crate::api::error::Error;
use crate::api::state::SentPrompt;
use crate::extensions::script::quick_replies::triggers;
use crate::prompt::build::chat_completion::request::prefix::broken;
use crate::prompt::build::reasoning::split::{Piece as Part, Split};
use crate::prompt::build::reasoning::stored::Kind;
use crate::prompt::regex::script::Placement;
use crate::provider::backend::{Event, Finish, Lifetime, ToolCall, Usage};
use crate::store::chats::Revision;
use crate::store::data_dir::changes::Change;

/// How often the other devices are sent a reply as it arrives.
const TOLD_EVERY: Duration = Duration::from_millis(200);

/// Where one reply goes and what it is held to. A group's round asks one of
/// these per member, over the same stream.
pub(super) struct Reply {
    pub shared: Shared,
    pub home: Home,
    pub chat: String,
    /// The chat's revision once the user's message, if any, is saved.
    pub revision: Revision,
    pub turn: Turn,
    pub stop: Arc<Notify>,
    /// The chat's key among the replies under way.
    pub slot: String,
    /// A generation beside the chat's own replies, which keeps nothing: no
    /// message, no variable and no world info timer, so the chat file and its
    /// revision stay as they were.
    pub aside: bool,
    pub out: mpsc::UnboundedSender<axum::response::sse::Event>,
}

/// What arrived before the reply ended.
#[derive(Default)]
pub(super) struct Arrived {
    pub text: String,
    pub reasoning: String,
    /// Where the reasoning came from, once some has arrived.
    kind: Option<Kind>,
    /// When the first reasoning arrived, and when the first text after it.
    thought: Option<(Instant, Option<Instant>)>,
    usage: Option<Usage>,
    finish: Option<Finish>,
    stopped: bool,
    failure: Option<Error>,
    /// The tools the model calls.
    pub calls: Vec<ToolCall>,
    /// When the other readers were last sent what arrived.
    told: Option<Instant>,
}

impl Arrived {
    /// Whether the reply ended on tool calls that may still run.
    fn calls_tools(&self, offered: bool) -> bool {
        offered && !self.calls.is_empty() && !self.stopped && self.failure.is_none()
    }
}

impl Reply {
    /// Asks for the reply, passes its pieces on, saves what arrived, and sends
    /// and answers [`Done`].
    ///
    /// A reply that calls tools has them run and asks again with their
    /// results, up to [`super::turn::tools::ROUNDS`] times.
    pub async fn run(mut self) -> Done {
        let mut cache_break = None;
        let mut round = 0;
        let mut billed: Option<Usage> = None;
        let mut done = loop {
            let mut arrived = self
                .receive(self.turn.split.clone(), round == 0, &mut cache_break)
                .await;
            billed = match (billed, arrived.usage) {
                (Some(earlier), Some(now)) => Some(Usage {
                    prompt: earlier.prompt + now.prompt,
                    cached: earlier.cached + now.cached,
                    completion: earlier.completion + now.completion,
                    cost: match (earlier.cost, now.cost) {
                        (Some(a), Some(b)) => Some(a + b),
                        (a, b) => a.or(b),
                    },
                }),
                (earlier, now) => now.or(earlier),
            };
            arrived.text = self.turn.cleaned(&arrived.text);
            arrived.text = self.turn.received(&arrived.text, self.turn.output);
            if !arrived.reasoning.is_empty() {
                arrived.reasoning = self.turn.received(&arrived.reasoning, Placement::Reasoning);
            }
            let offered = matches!(&self.turn.outgoing, Outgoing::Chat(chat) if chat.may_call());
            if !arrived.calls_tools(offered) {
                billed = self.priced(billed);
                if let Some(usage) = &mut arrived.usage {
                    usage.cost = billed.and_then(|total| total.cost);
                }
                break self.save(arrived, cache_break.take());
            }
            round += 1;
            if let Err(failed) = self.call_tools(&arrived, round).await {
                billed = self.priced(billed);
                let mut done = self.save(Arrived::default(), cache_break.take());
                done.error = Some(failed);
                break done;
            }
        };
        done.usage = billed.map(Used::of);
        if self.turn.plan.is_some() {
            self.shared.changes().announce(Change::Replied {
                card: self.home.card().map(str::to_owned),
                chat: self.chat.clone(),
            });
            let mut revision = Revision::new(done.revision.clone());
            triggers::ai_message(&self.shared, self.home.card(), &self.chat, &mut revision).await;
            done.revision = revision.to_string();
        }
        let _gone = self.out.send(Streamed::Done(&done).event());
        done
    }

    /// Fills in an estimated USD cost from cached model pricing when the
    /// provider reported token counts without a billed cost.
    fn priced(&self, usage: Option<Usage>) -> Option<Usage> {
        let mut usage = usage?;
        if usage.cost.is_none()
            && let Ok(settings) = self.shared.settings()
            && let Some(price) = self.shared.cached_price(&settings, self.turn.model())
        {
            usage.cost = price.cost(usage);
        }
        Some(usage)
    }

    /// Where this prompt stops starting with the one the chat sent last,
    /// ahead of the previous turn's deepest cache breakpoint, which is the
    /// prefix the provider could have read back. A turn run aside or sent to
    /// another model or provider is no part of that chain.
    fn cache_break(&self) -> Option<CacheBreak> {
        if self.aside {
            return None;
        }
        let key = self.slot.clone();
        let previous = self.shared.replies().last_sent(&key)?;
        let Outgoing::Chat(chat) = &self.turn.outgoing else {
            return None;
        };
        if previous.model != chat.request.model || previous.source != chat.source {
            return None;
        }
        let previous_cached = previous.cached_until?;
        chat.deepest_breakpoint()?;
        let found =
            broken(&previous.messages, &chat.prompt).filter(|found| found.at <= previous_cached)?;
        warn!(chat = %key, at = found.at, was = ?found.was, now = ?found.now, "the cached prefix broke");
        Some(CacheBreak::of(found))
    }

    /// Keeps this prompt as the one the chat sent last, which the next turn
    /// is compared against. A turn run aside is no part of that chain and
    /// leaves it as it is.
    fn keep_sent(&self) {
        if self.aside {
            return;
        }
        let Outgoing::Chat(chat) = &self.turn.outgoing else {
            return;
        };
        let ttl = match chat.request.caching.lifetime {
            Lifetime::FiveMinutes => Duration::from_secs(5 * 60),
            Lifetime::OneHour => Duration::from_secs(60 * 60),
        };
        self.shared.replies().keep_sent(
            &self.slot,
            SentPrompt {
                model: chat.request.model.clone(),
                source: chat.source.clone(),
                messages: chat.prompt.clone(),
                cached_until: chat.deepest_breakpoint(),
                prefix_seed: self.turn.prefix_seed,
                sent_at: Instant::now(),
                ttl,
            },
        );
    }

    /// The reply's events, its text through `split` when there is one. A
    /// model that sends reasoning of its own before any text has passed ends
    /// the split, as SillyTavern parses no reply that brought its reasoning
    /// apart.
    async fn receive(
        &self,
        mut split: Option<Split>,
        check_cache: bool,
        cache_break: &mut Option<CacheBreak>,
    ) -> Arrived {
        let mut arrived = Arrived::default();
        let asked = tokio::select! {
            asked = self.turn.ask(&self.shared) => asked,
            () = self.stop.notified() => {
                arrived.stopped = true;
                return arrived;
            }
        };
        let mut events = match asked {
            Ok(events) => {
                if check_cache {
                    *cache_break = self.cache_break();
                }
                self.keep_sent();
                events
            }
            Err(failure) => {
                arrived.failure = Some(failure);
                return arrived;
            }
        };
        loop {
            let next = tokio::select! {
                next = events.next() => next,
                () = self.stop.notified() => {
                    arrived.stopped = true;
                    break;
                }
            };
            match next {
                None => break,
                Some(Err(failure)) => {
                    arrived.failure = Some(failure.into());
                    break;
                }
                Some(Ok(event)) => self.handle(event, &mut split, &mut arrived).await,
            }
        }
        if let Some(split) = split.as_mut() {
            self.take(split.finish(), &mut arrived).await;
        }
        arrived
    }

    /// Passes `event` on and keeps it.
    async fn handle(&self, event: Event, split: &mut Option<Split>, arrived: &mut Arrived) {
        match event {
            Event::Text(text) => {
                let parts = match split.as_mut() {
                    Some(split) => split.push(&text),
                    None => vec![Part::Text(text)],
                };
                self.take(parts, arrived).await;
            }
            Event::Reasoning(text) => {
                arrived.kind.get_or_insert(Kind::Model);
                if arrived.text.is_empty()
                    && let Some(mut dropped) = split.take()
                {
                    self.take(dropped.finish(), arrived).await;
                }
                self.take(vec![Part::Reasoning(text)], arrived).await;
            }
            Event::Finish(finish) => arrived.finish = Some(finish),
            Event::Usage(usage) => arrived.usage = Some(usage),
            Event::ToolCalls(calls) => arrived.calls = calls,
        }
    }

    /// Passes `parts` on and keeps them.
    async fn take(&self, parts: Vec<Part>, arrived: &mut Arrived) {
        for part in parts {
            match part {
                Part::Text(text) if !text.is_empty() => {
                    if let Some((_, ended)) = &mut arrived.thought {
                        ended.get_or_insert_with(Instant::now);
                    }
                    self.pass(Streamed::Text(Piece { text: text.clone() }))
                        .await;
                    arrived.text.push_str(&text);
                }
                Part::Reasoning(text) if !text.is_empty() => {
                    arrived
                        .thought
                        .get_or_insert_with(|| (Instant::now(), None));
                    arrived.kind.get_or_insert(Kind::Parsed);
                    self.pass(Streamed::Reasoning(Piece { text: text.clone() }))
                        .await;
                    arrived.reasoning.push_str(&text);
                }
                Part::Text(_) | Part::Reasoning(_) => {}
            }
        }
        self.tell(arrived);
    }

    /// Sends what arrived so far to every device reading the changes, a few
    /// times a second at most. A reply that does not go into the chat, as an
    /// impersonation or a quiet reply does not, is nobody else's to see.
    fn tell(&self, arrived: &mut Arrived) {
        let changes = self.shared.changes();
        if self.turn.plan.is_none() || !changes.read() {
            return;
        }
        if arrived.told.is_some_and(|told| told.elapsed() < TOLD_EVERY) {
            return;
        }
        arrived.told = Some(Instant::now());
        changes.announce(Change::Replying {
            card: self.home.card().map(str::to_owned),
            chat: self.chat.clone(),
            speaker: self.turn.character.clone(),
            text: arrived.text.clone(),
            reasoning: arrived.reasoning.clone(),
        });
    }

    async fn pass(&self, piece: Streamed<'_>) {
        let _gone = self.out.send(piece.event());
    }
}
