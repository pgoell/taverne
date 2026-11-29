//! A reply under way: the provider's events passed on as they arrive, and the
//! chat saved once the reply ends, is stopped, fails, or loses its reader.

use std::sync::Arc;

use futures_util::StreamExt;
use serde_json::{Map, Value};
use tokio::sync::{Notify, mpsc};
use tracing::warn;

use super::turn::{Home, Plan, Turn};
use super::{CacheBreak, Done, Ended, Piece, Shared, Used, event};
use crate::api::error::Error;
use crate::api::routes::chats::now;
use crate::format::chat::{Chat, NewMessage, Speaker};
use crate::prompt::build::chat_completion::prefix::broken;
use crate::provider::backend::{Backend, Event, Finish, Usage};
use crate::provider::error::ProviderError;
use crate::provider::key::Key;
use crate::provider::openrouter::client::Client;
use crate::store::chats::{ChatError, Revision};

/// Where the replies to one chat go and what they are held to: one line per
/// request, which a group's round asks several replies over.
pub(super) struct Line {
    pub shared: Shared,
    pub home: Home,
    pub chat: String,
    pub key: Key,
    pub stop: Arc<Notify>,
    /// The chat's key among the replies under way.
    pub slot: String,
    pub out: mpsc::Sender<axum::response::sse::Event>,
}

/// What arrived before the reply ended.
#[derive(Default)]
struct Arrived {
    text: String,
    reasoning: String,
    usage: Option<Usage>,
    finish: Option<Finish>,
    stopped: bool,
    failure: Option<ProviderError>,
}

impl Line {
    /// Asks for `turn`'s reply to the chat at `revision`, passes its pieces
    /// on, saves what arrived, and sends and answers [`Done`].
    pub async fn answer(&self, mut turn: Turn, revision: &Revision) -> Done {
        let cache_break = self.cache_break(&turn);
        let mut arrived = self.receive(&turn).await;
        arrived.text = turn.received(&arrived.text);
        let done = self.save(&turn, revision, arrived, cache_break);
        let _gone = self.out.send(event("done", &done)).await;
        done
    }

    /// Whether the reader of the replies went away.
    pub fn is_gone(&self) -> bool {
        self.out.is_closed()
    }

    /// Where this prompt stops starting with the one the chat sent last,
    /// when that is before the deepest cache breakpoint, which is the prefix
    /// the provider could have read back.
    fn cache_break(&self, turn: &Turn) -> Option<CacheBreak> {
        let key = self.slot.clone();
        let previous = self.shared.replies().last_sent(&key)?;
        let deepest = *turn.breakpoints().last()?;
        let found = broken(&previous, &turn.prompt).filter(|found| found.at <= deepest)?;
        warn!(chat = %key, at = found.at, was = ?found.was, now = ?found.now, "the cached prefix broke");
        Some(CacheBreak::of(found))
    }

    async fn receive(&self, turn: &Turn) -> Arrived {
        let mut arrived = Arrived::default();
        let client = Client::new(self.key.clone(), self.shared.models());
        let asked = tokio::select! {
            asked = client.reply(&turn.request) => asked,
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
                    .keep_sent(&self.slot, turn.prompt.clone());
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
                Some(Ok(Event::Text(text))) => {
                    self.pass("text", &text).await;
                    arrived.text.push_str(&text);
                }
                Some(Ok(Event::Reasoning(text))) => {
                    self.pass("reasoning", &text).await;
                    arrived.reasoning.push_str(&text);
                }
                Some(Ok(Event::Finish(finish))) => arrived.finish = Some(finish),
                Some(Ok(Event::Usage(usage))) => arrived.usage = Some(usage),
            }
        }
        arrived
    }

    async fn pass(&self, name: &str, text: &str) {
        let piece = Piece {
            text: text.to_owned(),
        };
        let _gone = self.out.send(event(name, &piece)).await;
    }

    /// Writes what arrived into the chat, with the variables and the world
    /// info timers the build left. A reply that brought no text changes
    /// nothing, so a failed or stopped request loses nothing the chat held.
    fn save(
        &self,
        turn: &Turn,
        revision: &Revision,
        mut arrived: Arrived,
        cache_break: Option<CacheBreak>,
    ) -> Done {
        let ended = ended(&arrived);
        let mut done = Done {
            revision: revision.to_string(),
            index: None,
            swipe: None,
            message: None,
            finish: ended,
            usage: arrived.usage.map(Used::of),
            cache_break,
            error: arrived.failure.take().map(Error::from),
        };
        if arrived.text.is_empty() {
            return done;
        }
        let extra = extra(turn, &arrived);
        let saved =
            self.shared
                .chats()
                .change(self.home.folder(), &self.chat, revision, now(), |chat| {
                    let (index, swipe) = apply(turn, chat, &arrived.text, extra)?;
                    keep_state(turn, chat);
                    Ok((index, swipe, chat.lines()[index].clone()))
                });
        match saved {
            Ok(((index, swipe, message), revision)) => {
                done.revision = revision.to_string();
                done.index = Some(index);
                done.swipe = swipe;
                done.message = Some(message);
                if let Err(failed) = self.keep_global(turn) {
                    done.error.get_or_insert(failed);
                }
            }
            Err(failed) => done.error = Some(Error::from(failed)),
        }
        done
    }

    /// The global variables, written back into the settings when the build
    /// changed them.
    fn keep_global(&self, turn: &Turn) -> Result<(), Error> {
        let global = turn.variables.global();
        let held = self
            .shared
            .settings()?
            .variables()
            .cloned()
            .unwrap_or_default();
        if &held == global {
            return Ok(());
        }
        self.shared.change_settings(|settings| {
            settings.set_variables(global);
            Ok(())
        })
    }
}

/// Puts the reply where the plan says.
fn apply(
    turn: &Turn,
    chat: &mut Chat,
    text: &str,
    extra: Map<String, Value>,
) -> Result<(usize, Option<usize>), ChatError> {
    let new = |text: &str| {
        let mut message = NewMessage::new(
            Speaker::Character(turn.character.clone()),
            text.trim().to_owned(),
            now(),
        );
        message.extra = extra.clone();
        message.avatar.clone_from(&turn.avatar);
        message
    };
    match turn.plan {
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
            if !chat.edit(index, &format!("{before}{text}")) || !chat.set_extra(index, extra) {
                return Err(ChatError::NoMessage(index));
            }
            Ok((index, None))
        }
    }
}

/// The chat's own variables and the world info timers, as the build left
/// them. A chat with no header has nowhere to keep them.
fn keep_state(turn: &Turn, chat: &mut Chat) {
    let held = chat
        .header()
        .and_then(|header| header.variables())
        .cloned()
        .unwrap_or_default();
    if &held != turn.variables.chat() {
        let _kept = chat.set_variables(turn.variables.chat());
    }
    if let Some(timers) = &turn.timers {
        let _kept = chat.set_metadata("timedWorldInfo", Some(timers.clone()));
    }
}

/// `extra` of the saved message: what SillyTavern writes, `api`, `model`,
/// `reasoning` and `token_count`, and the tokens the reply was billed for.
fn extra(turn: &Turn, arrived: &Arrived) -> Map<String, Value> {
    let mut extra = Map::new();
    extra.insert("api".to_owned(), "openrouter".into());
    extra.insert("model".to_owned(), turn.request.model.clone().into());
    if let Some(round) = turn.gen_id {
        extra.insert("gen_id".to_owned(), round.into());
    }
    if !arrived.reasoning.is_empty() {
        extra.insert("reasoning".to_owned(), arrived.reasoning.clone().into());
    }
    if let Some(usage) = arrived.usage {
        extra.insert("token_count".to_owned(), usage.completion.into());
        if let Ok(used) = serde_json::to_value(Used::of(usage)) {
            extra.insert("usage".to_owned(), used);
        }
    }
    extra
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
