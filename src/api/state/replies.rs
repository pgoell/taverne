use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use tokio::sync::Notify;

use crate::api::error::{Code, Error};
use crate::extensions::script::run::effect::Answers;
use crate::prompt::build::chat_completion::message::Message;
use crate::prompt::macros::context::Clock;

/// Why a chat could not start a new reply or script run.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Busy {
    /// This chat already has a reply or script under way.
    Chat,
    /// The server-wide cap on concurrent replies has been reached.
    Limit,
}

impl Busy {
    pub(crate) fn into_error(self, chat_message: &'static str) -> Error {
        match self {
            Self::Chat => Error::new(Code::Conflict, chat_message),
            Self::Limit => Error::new(
                Code::TooManyRequests,
                "too many replies in progress; wait for another reply to finish",
            ),
        }
    }
}

/// The prompt a chat last sent to a provider that answered it, how far into
/// `messages` the provider's cached prefix reached, and the pinned clock and
/// random seed that produced its pre-history prompts until `ttl` elapses.
#[derive(Clone, Debug)]
pub(crate) struct SentPrompt {
    pub(crate) model: String,
    pub(crate) source: String,
    pub(crate) messages: Vec<Message>,
    pub(crate) cached_until: Option<usize>,
    pub(crate) prefix_seed: Option<(Clock, u64)>,
    pub(crate) sent_at: Instant,
    pub(crate) ttl: Duration,
}

/// The replies under way, at most one per chat, each with the signal that
/// stops it; the prompt each chat sent last, which the next turn's prompt is
/// held against to find where the provider's cached prefix broke; and where a
/// running script's suspended effects take their answers from.
#[derive(Debug, Default)]
pub(crate) struct Replies {
    running: Mutex<HashMap<String, Arc<Notify>>>,
    sent: Mutex<HashMap<String, SentPrompt>>,
    asking: Mutex<HashMap<String, Arc<Answers>>>,
    max_concurrent: Option<usize>,
}

impl Replies {
    pub(crate) fn with_max_concurrent(max_concurrent: Option<usize>) -> Self {
        Self {
            max_concurrent,
            ..Self::default()
        }
    }

    /// Takes the chat `key` for one reply, and answers the signal that stops
    /// it, or [`Busy::Chat`] when a reply to that chat is under way already, or
    /// [`Busy::Limit`] when the global concurrent reply cap has been reached.
    pub(crate) fn start(&self, key: &str) -> Result<Arc<Notify>, Busy> {
        let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        if running.contains_key(key) {
            return Err(Busy::Chat);
        }
        if self
            .max_concurrent
            .is_some_and(|limit| running.len() >= limit)
        {
            return Err(Busy::Limit);
        }
        let stop = Arc::new(Notify::new());
        running.insert(key.to_owned(), Arc::clone(&stop));
        Ok(stop)
    }

    /// Stops the reply under way to chat `key`, and answers whether there was
    /// one.
    pub(crate) fn stop(&self, key: &str) -> bool {
        let running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        running.get(key).map(|stop| stop.notify_one()).is_some()
    }

    /// Frees the chat `key` for the next reply, and drops where a script
    /// that ran in it read its answers.
    pub(crate) fn finish(&self, key: &str) {
        let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        running.remove(key);
        let mut asking = self.asking.lock().unwrap_or_else(PoisonError::into_inner);
        asking.remove(key);
    }

    /// Takes `answers` as where the script running in chat `key` reads the
    /// answers to its effects, until [`Self::finish`] frees the chat.
    pub(crate) fn asking(&self, key: &str, answers: Arc<Answers>) {
        let mut asking = self.asking.lock().unwrap_or_else(PoisonError::into_inner);
        asking.insert(key.to_owned(), answers);
    }

    /// Hands `value` to the effect that carries `ticket` in the script
    /// running in chat `key`, and answers whether one was waiting for it.
    ///
    /// An answer to an effect the run has moved past, or to a chat running no
    /// script, is dropped rather than given to the wrong step.
    pub(crate) fn answer(&self, key: &str, ticket: u64, value: String) -> bool {
        let asking = self.asking.lock().unwrap_or_else(PoisonError::into_inner);
        asking
            .get(key)
            .is_some_and(|answers| answers.answer(ticket, value))
    }

    /// The prompt chat `key` last sent to a provider that answered it.
    pub(crate) fn last_sent(&self, key: &str) -> Option<SentPrompt> {
        let sent = self.sent.lock().unwrap_or_else(PoisonError::into_inner);
        sent.get(key).cloned()
    }

    /// The pinned `(clock, random_seed)` of chat `key`'s active cache window,
    /// or `None` once the previous turn's cache TTL has elapsed.
    pub(crate) fn prefix_seed(&self, key: &str) -> Option<(Clock, u64)> {
        let sent = self.sent.lock().unwrap_or_else(PoisonError::into_inner);
        let held = sent.get(key)?;
        (held.sent_at.elapsed() < held.ttl)
            .then_some(held.prefix_seed)
            .flatten()
    }

    /// Keeps `prompt` as the one chat `key` last sent to a provider that
    /// answered it.
    pub(crate) fn keep_sent(&self, key: &str, prompt: SentPrompt) {
        let mut sent = self.sent.lock().unwrap_or_else(PoisonError::into_inner);
        sent.insert(key.to_owned(), prompt);
    }
}
