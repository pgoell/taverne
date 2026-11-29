use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use serde::Serialize;
use serde_json::Value as Json;
use tokio::sync::{mpsc, oneshot};

use super::error::Error;

/// What a run tells its reader while it runs.
///
/// A command that only writes text sends [`Event::Output`]. A command that
/// needs the browser sends [`Event::Effect`], whose [`Effect`] names the
/// command and carries what it asked with, so a group added later needs no new
/// event: a toast, a dialog and the clipboard are all one `Effect` apart.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    /// Text a command wrote for the reader to show, such as `/echo`.
    Output {
        /// The text.
        text: String,
    },
    /// Something only the client can do.
    Effect(Effect),
    /// The run finished; `pipe` is the last command's value.
    Done {
        /// The pipe as the run left it.
        pipe: String,
    },
    /// The run stopped before its last command.
    Error {
        /// What went wrong.
        message: String,
        /// Which command it was, when the failure names one.
        command: Option<String>,
        /// The line it stands on, counted from 1.
        line: Option<usize>,
        /// The column it stands at, counted from 1.
        column: Option<usize>,
        /// Whether `/abort quiet=true` asked for the reason to stay hidden.
        quiet: bool,
    },
}

/// Something the client does for a command the server cannot run itself.
///
/// `command` is the command's name without its `/`, `data` is what the command
/// was given, and `answer` is set when the run waits for a value back, which
/// the client sends to [`Sink::answer`].
#[derive(Clone, Debug, Serialize)]
pub struct Effect {
    /// The command's name, without its `/`.
    pub command: String,
    /// What the command asks for, in the shape that command's group defines.
    pub data: Json,
    /// The ticket a reply carries, when the command waits for one.
    pub answer: Option<u64>,
}

/// The run's reader went away, so nothing it is told can arrive.
#[derive(Clone, Copy, Debug)]
pub struct Gone;

/// Where a run's events go, and where the answers to its effects come back.
#[derive(Debug)]
pub struct Sink {
    out: mpsc::Sender<Event>,
    waiting: Mutex<HashMap<u64, oneshot::Sender<String>>>,
    next: AtomicU64,
}

impl Sink {
    /// A sink that sends every event into `out`.
    #[must_use]
    pub fn new(out: mpsc::Sender<Event>) -> Self {
        Self {
            out,
            waiting: Mutex::default(),
            next: AtomicU64::new(1),
        }
    }

    /// Sends one event, failing once the reader has gone.
    pub async fn send(&self, event: Event) -> Result<(), Gone> {
        self.out.send(event).await.map_err(|_| Gone)
    }

    /// Sends text for the reader to show.
    pub async fn say(&self, text: impl Into<String>) -> Result<(), Gone> {
        self.send(Event::Output { text: text.into() }).await
    }

    /// Asks the client to run `command` with `data` and waits for the value it
    /// sends back through [`Self::answer`].
    pub async fn ask(&self, command: &str, data: Json) -> Result<String, Gone> {
        let ticket = self.next.fetch_add(1, Ordering::Relaxed);
        let (reply, answer) = oneshot::channel();
        self.held().insert(ticket, reply);
        let sent = self
            .send(Event::Effect(Effect {
                command: command.to_owned(),
                data,
                answer: Some(ticket),
            }))
            .await;
        if sent.is_err() {
            self.held().remove(&ticket);
            return Err(Gone);
        }
        answer.await.map_err(|_| Gone)
    }

    /// Hands the answer to the effect that carried `ticket` to the command
    /// waiting for it, and answers whether one was waiting.
    pub fn answer(&self, ticket: u64, value: String) -> bool {
        let Some(reply) = self.held().remove(&ticket) else {
            return false;
        };
        reply.send(value).is_ok()
    }

    fn held(&self) -> std::sync::MutexGuard<'_, HashMap<u64, oneshot::Sender<String>>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The signal that ends a whole run: `/abort`, a client that went away, or a
/// route that was asked to stop the run.
#[derive(Clone, Debug, Default)]
pub struct Abort(Arc<Stopped>);

#[derive(Debug, Default)]
struct Stopped {
    set: AtomicBool,
    reason: Mutex<Option<(String, bool)>>,
}

impl Abort {
    /// Ends the run, with the reason the client is shown unless `quiet`.
    pub fn stop(&self, reason: impl Into<String>, quiet: bool) {
        let mut held = self.0.reason.lock().unwrap_or_else(PoisonError::into_inner);
        if held.is_none() {
            *held = Some((reason.into(), quiet));
        }
        self.0.set.store(true, Ordering::SeqCst);
    }

    /// Whether the run is to end.
    #[must_use]
    pub fn is_stopped(&self) -> bool {
        self.0.set.load(Ordering::SeqCst)
    }

    /// The failure a stopped run ends with, or `None` while it runs.
    #[must_use]
    pub fn failure(&self) -> Option<Error> {
        if !self.is_stopped() {
            return None;
        }
        let held = self.0.reason.lock().unwrap_or_else(PoisonError::into_inner);
        let (reason, quiet) = held
            .clone()
            .unwrap_or_else(|| ("the run was stopped".to_owned(), false));
        Some(Error::Aborted { reason, quiet })
    }
}
