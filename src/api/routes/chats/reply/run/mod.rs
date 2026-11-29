//! A reply under way: the provider's events passed on as they arrive, and the
//! chat saved once the reply ends, is stopped, fails, or loses its reader.
//!
//! [`ask`] drives all of that from the library rather than from a route, so a
//! script's generation commands ask for a reply the way the route does.

/// Asking for a reply from the library, over a chat the caller names.
pub(in crate::api::routes::chats::reply) mod ask;
/// A generation with no chat behind it.
pub(in crate::api::routes::chats::reply) mod raw;

use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use serde_json::{Map, Value};
use tokio::sync::{Notify, mpsc};
use tracing::warn;

use super::turn::Turn;
use super::turn::cast::Home;
use super::turn::plan::Plan;
use super::{CacheBreak, Done, Ended, Piece, Shared, Streamed, Used};
use crate::api::error::Error;
use crate::api::routes::chats::now;
use crate::format::chat::{Chat, NewMessage, Speaker};
use crate::prompt::build::chat_completion::request::prefix::broken;
use crate::prompt::build::reasoning::split::{Piece as Part, Split};
use crate::prompt::build::reasoning::stored::{Kind, Reasoning};
use crate::prompt::macros::context::variables::Store;
use crate::prompt::regex::script::Placement;
use crate::provider::backend::{Backend, Event, Events, Finish, ToolCall, Usage};
use crate::provider::error::ProviderError;
use crate::provider::key::Key;
use crate::provider::openrouter::client::{Client, KEY_VAR};
use crate::store::chats::{ChatError, Revision};
use crate::store::data_dir::changes::Change;
use crate::store::settings::file::Settings;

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
    /// The OpenRouter key, which a text completion turn goes without.
    pub key: Option<Key>,
    pub stop: Arc<Notify>,
    /// The chat's key among the replies under way.
    pub slot: String,
    pub out: mpsc::Sender<axum::response::sse::Event>,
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
    failure: Option<ProviderError>,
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
        let mut cache_break = self.cache_break();
        let mut round = 0;
        let mut billed: Option<Usage> = None;
        let mut done = loop {
            let mut arrived = self.receive(self.turn.split.clone()).await;
            billed = match (billed, arrived.usage) {
                (Some(earlier), Some(now)) => Some(Usage {
                    prompt: earlier.prompt + now.prompt,
                    cached: earlier.cached + now.cached,
                    completion: earlier.completion + now.completion,
                }),
                (earlier, now) => now.or(earlier),
            };
            arrived.text = self.turn.cleaned(&arrived.text);
            arrived.text = self.turn.received(&arrived.text, self.turn.output);
            if !arrived.reasoning.is_empty() {
                arrived.reasoning = self.turn.received(&arrived.reasoning, Placement::Reasoning);
            }
            if !arrived
                .calls_tools(self.turn.request.may_call && !self.turn.request.tools.is_empty())
            {
                break self.save(arrived, cache_break.take());
            }
            round += 1;
            if let Err(failed) = self.call_tools(&arrived, round).await {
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
        }
        let sent = Streamed::Done(Box::new(done));
        let _gone = self.out.send(sent.event()).await;
        let Streamed::Done(done) = sent else {
            unreachable!("sent is the Done built above")
        };
        *done
    }

    /// Where this prompt stops starting with the one the chat sent last,
    /// when that is before the deepest cache breakpoint, which is the prefix
    /// the provider could have read back.
    fn cache_break(&self) -> Option<CacheBreak> {
        let key = self.slot.clone();
        let previous = self.shared.replies().last_sent(&key)?;
        let deepest = self.turn.deepest_breakpoint()?;
        let found = broken(&previous, &self.turn.prompt).filter(|found| found.at <= deepest)?;
        warn!(chat = %key, at = found.at, was = ?found.was, now = ?found.now, "the cached prefix broke");
        Some(CacheBreak::of(found))
    }

    /// The reply's events, its text through `split` when there is one. A
    /// model that sends reasoning of its own before any text has passed ends
    /// the split, as SillyTavern parses no reply that brought its reasoning
    /// apart.
    async fn receive(&self, mut split: Option<Split>) -> Arrived {
        let mut arrived = Arrived::default();
        let asked = tokio::select! {
            asked = self.ask() => asked,
            () = self.stop.notified() => {
                arrived.stopped = true;
                return arrived;
            }
            () = self.out.closed() => {
                arrived.stopped = true;
                return arrived;
            }
        };
        let mut events = match asked {
            Ok(events) => {
                self.shared
                    .replies()
                    .keep_sent(&self.slot, self.turn.prompt.clone());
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
                () = self.out.closed() => {
                    arrived.stopped = true;
                    break;
                }
            };
            match next {
                None => break,
                Some(Err(failure)) => {
                    arrived.failure = Some(failure);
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

    /// Asks the text completion server or OpenRouter for the reply.
    async fn ask(&self) -> Result<Events, ProviderError> {
        if let Some(text) = &self.turn.text {
            return text.ask().await;
        }
        let key = self.key.clone().ok_or_else(|| ProviderError::NoKey {
            var: KEY_VAR.to_owned(),
        })?;
        Client::new(key, self.shared.models())
            .reply(&self.turn.request)
            .await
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

    async fn pass(&self, piece: Streamed) {
        let _gone = self.out.send(piece.event()).await;
    }

    /// Writes what arrived into the chat, with the variables and the world
    /// info timers the build left. A reply that brought neither text nor
    /// reasoning changes nothing, so a failed or stopped request loses nothing
    /// the chat held.
    fn save(&self, mut arrived: Arrived, cache_break: Option<CacheBreak>) -> Done {
        let ended = ended(&arrived);
        if self.turn.plan.is_some() {
            arrived.text = self.turn.kept(&arrived.text);
        }
        let mut done = Done {
            revision: self.revision.to_string(),
            index: None,
            swipe: None,
            message: None,
            text: None,
            finish: ended,
            usage: arrived.usage.map(Used::of),
            cache_break,
            error: arrived.failure.take().map(Error::from),
            left_out: self.turn.left_out.clone(),
        };
        if arrived.text.is_empty() && arrived.reasoning.is_empty() {
            return done;
        }
        let Some(plan) = self.turn.plan.clone() else {
            done.text = Some(arrived.text.trim().to_owned());
            self.keep_aside(&mut done);
            return done;
        };
        let extra = self.extra(&arrived);
        let saved = self.shared.chats().change(
            self.home.folder(),
            &self.chat,
            &self.revision,
            now(),
            |chat| {
                self.keep_state(chat);
                let (index, swipe) = self.apply(&plan, chat, &arrived.text, extra)?;
                Ok((index, swipe, chat.lines()[index].clone()))
            },
        );
        match saved {
            Ok(((index, swipe, message), revision)) => {
                done.revision = revision.to_string();
                done.index = Some(index);
                done.swipe = swipe;
                done.message = Some(message);
                if let Err(failed) = self.keep_global() {
                    done.error.get_or_insert(failed);
                }
            }
            Err(failed) => done.error = Some(Error::from(failed)),
        }
        done
    }

    /// What an impersonation or a quiet reply changed besides the chat's
    /// messages, which it leaves alone: the variables and the world info
    /// timers, kept as SillyTavern keeps them for every generation.
    fn keep_aside(&self, done: &mut Done) {
        let held = match self.shared.chats().open(self.home.folder(), &self.chat) {
            Ok(opened) => opened.chat,
            Err(failed) => {
                done.error = Some(Error::from(failed));
                return;
            }
        };
        let mut kept = held.clone();
        self.keep_state(&mut kept);
        if kept.lines() != held.lines() {
            let saved = self.shared.chats().change(
                self.home.folder(),
                &self.chat,
                &self.revision,
                now(),
                |chat| {
                    self.keep_state(chat);
                    Ok(())
                },
            );
            match saved {
                Ok(((), revision)) => done.revision = revision.to_string(),
                Err(failed) => done.error = Some(Error::from(failed)),
            }
        }
        if let Err(failed) = self.keep_global() {
            done.error.get_or_insert(failed);
        }
    }

    /// Puts the reply where the plan says.
    pub(super) fn apply(
        &self,
        plan: &Plan,
        chat: &mut Chat,
        text: &str,
        extra: Map<String, Value>,
    ) -> Result<(usize, Option<usize>), ChatError> {
        let new = |text: &str| {
            let mut message = NewMessage::new(
                Speaker::Character(self.turn.character.clone()),
                text.trim().to_owned(),
                now(),
            );
            message.extra = extra.clone();
            message.avatar.clone_from(&self.turn.avatar);
            message
        };
        match *plan {
            Plan::Append => Ok((chat.append(new(text)), None)),
            Plan::Replace(index) => {
                if !chat.delete(index) {
                    return Err(ChatError::NoMessage(index));
                }
                Ok((chat.append(new(text)), None))
            }
            Plan::Swipe(index) => {
                let swipe = chat
                    .add_swipe(index, text.trim(), now())
                    .ok_or(ChatError::NoSwipe(index))?;
                if !chat.pick_swipe(index, swipe) || !chat.set_extra(index, extra) {
                    return Err(ChatError::NoSwipe(index));
                }
                Ok((index, Some(swipe)))
            }
            Plan::Continue(index) => {
                let before = chat
                    .message(index)
                    .ok_or(ChatError::NoMessage(index))?
                    .text()
                    .to_owned();
                let postfix = if before.is_empty() || before.ends_with(' ') {
                    ""
                } else {
                    self.turn.builder.continue_postfix.as_str()
                };
                let continued = format!("{before}{postfix}{text}");
                if !chat.edit(index, &continued) || !chat.set_extra(index, extra) {
                    return Err(ChatError::NoMessage(index));
                }
                Ok((index, None))
            }
        }
    }

    /// The chat's own variables, the world info timers and the resolved
    /// greeting, as the build left them. A chat with no header has nowhere to
    /// keep the first two.
    ///
    /// Only the names the turn itself wrote are applied, so that a name a
    /// tool's closure set while the reply ran is kept rather than written over
    /// with the map the turn started from.
    pub(super) fn keep_state(&self, chat: &mut Chat) {
        let held = chat
            .header()
            .and_then(|header| header.variables())
            .cloned()
            .unwrap_or_default();
        let wanted = self.turn.variables.applied(
            Store::Chat,
            self.turn.variables_before.chat(),
            held.clone(),
        );
        if held != wanted {
            let _kept = chat.set_variables(&wanted);
        }
        if let Some(greeting) = &self.turn.greeting {
            greeting.keep(chat);
        }
        if let Some(timers) = &self.turn.timers {
            let _kept = chat.set_metadata("timedWorldInfo", Some(timers.clone()));
        }
    }

    /// The global variables, written back into the settings when the build
    /// changed them, again only in the names the turn itself wrote.
    fn keep_global(&self) -> Result<(), Error> {
        let held = self
            .shared
            .settings()?
            .variables()
            .cloned()
            .unwrap_or_default();
        let wanted = self.turn.variables.applied(
            Store::Global,
            self.turn.variables_before.global(),
            held.clone(),
        );
        if held == wanted {
            return Ok(());
        }
        Settings::change(self.shared.data(), |settings| {
            settings.set_variables(&wanted);
            Ok(())
        })
    }

    /// `extra` of the saved message: what SillyTavern writes, `api`, `model`,
    /// the reasoning keys and `token_count`, and the tokens the reply was
    /// billed for. A continued message's new reasoning follows what it held.
    pub(super) fn extra(&self, arrived: &Arrived) -> Map<String, Value> {
        let mut extra = Map::new();
        let api = self
            .turn
            .text
            .as_ref()
            .map_or("openrouter", |text| text.server.api.as_str());
        extra.insert("api".to_owned(), api.into());
        extra.insert("model".to_owned(), self.turn.request.model.clone().into());
        if let Some(round) = self.turn.gen_id {
            extra.insert("gen_id".to_owned(), round.into());
        }
        if !arrived.reasoning.is_empty() {
            let earlier = self.turn.earlier.as_ref().map(|held| held.text.as_str());
            let reasoning = Reasoning {
                text: format!("{}{}", earlier.unwrap_or_default(), arrived.reasoning),
                duration: arrived.thought.map(|(began, ended)| {
                    let took = ended.unwrap_or_else(Instant::now) - began;
                    u64::try_from(took.as_millis()).unwrap_or(u64::MAX)
                }),
                kind: arrived.kind,
            };
            extra.extend(reasoning.to_extra());
        }
        if let Some(usage) = arrived.usage {
            extra.insert("token_count".to_owned(), usage.completion.into());
            if let Ok(used) = serde_json::to_value(Used::of(usage)) {
                extra.insert("usage".to_owned(), used);
            }
        }
        extra
    }
}

fn ended(arrived: &Arrived) -> Ended {
    if arrived.failure.is_some() {
        return Ended::Failed;
    }
    if arrived.stopped {
        return Ended::Stopped;
    }
    match &arrived.finish {
        Some(Finish::Length) => Ended::Length,
        Some(Finish::Refused) => Ended::Refused,
        _ => Ended::Stop,
    }
}
