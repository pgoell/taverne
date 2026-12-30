use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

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

/// The effects a run is suspended on, and where their answers arrive.
///
/// It is held apart from the [`Sink`] so that a route can answer an effect,
/// or end every wait, without holding the channel the run's events go down.
/// What closes that channel is the reader going away, and a run whose events
/// nobody reads is over.
#[derive(Debug)]
pub struct Answers {
    waiting: Mutex<Waiting>,
    next: AtomicU64,
}

#[derive(Debug)]
enum Waiting {
    Open(HashMap<u64, oneshot::Sender<String>>),
    Closed,
}

impl Default for Answers {
    /// Tickets start at 1, so that a client can read the `answer` of an
    /// effect as "there is one": 0 is falsy in JavaScript.
    fn default() -> Self {
        Self {
            waiting: Mutex::new(Waiting::Open(HashMap::new())),
            next: AtomicU64::new(1),
        }
    }
}

impl Answers {
    /// Hands the answer to the effect that carried `ticket` to the command
    /// waiting for it, and answers whether one was waiting.
    ///
    /// An answer to a ticket the run has moved past is dropped, so a late one
    /// is never taken for the value of another step.
    pub fn answer(&self, ticket: u64, value: String) -> bool {
        self.remove(ticket)
            .is_some_and(|reply| reply.send(value).is_ok())
    }

    /// Ends every wait and refuses the next one, because the reader that
    /// would answer has gone.
    ///
    /// An effect the run is suspended on would otherwise wait for an answer
    /// nobody can send: its event already went out, so nothing else tells the
    /// run that its reader left.
    pub fn close(&self) {
        *self.held() = Waiting::Closed;
    }

    /// The ticket a reply carries, and the channel its value arrives on, or
    /// `None` once the reader has gone.
    fn take(&self) -> Option<(u64, oneshot::Receiver<String>)> {
        let ticket = self.next.fetch_add(1, Ordering::Relaxed);
        let (reply, answer) = oneshot::channel();
        match &mut *self.held() {
            Waiting::Open(replies) => replies.insert(ticket, reply),
            Waiting::Closed => return None,
        };
        Some((ticket, answer))
    }

    fn remove(&self, ticket: u64) -> Option<oneshot::Sender<String>> {
        match &mut *self.held() {
            Waiting::Open(replies) => replies.remove(&ticket),
            Waiting::Closed => None,
        }
    }

    fn held(&self) -> MutexGuard<'_, Waiting> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Where a run's events go, with the effects it waits on beside them.
#[derive(Debug)]
pub struct Sink {
    /// Where the events go, `None` for a run nobody watches.
    out: Option<mpsc::Sender<Event>>,
    answers: Arc<Answers>,
    suspended_nanos: AtomicU64,
}

impl Sink {
    /// A sink that sends every event into `out`.
    #[must_use]
    pub fn new(out: mpsc::Sender<Event>) -> Self {
        Self {
            out: Some(out),
            answers: Arc::default(),
            suspended_nanos: AtomicU64::new(0),
        }
    }

    /// A sink for a run nobody watches, which an automatic quick reply run
    /// is: its events are dropped, and an effect only a client could answer
    /// reads the empty string at once rather than waiting for an answer that
    /// cannot come.
    #[must_use]
    pub fn detached() -> Self {
        Self {
            out: None,
            answers: Arc::default(),
            suspended_nanos: AtomicU64::new(0),
        }
    }

    /// Cumulative time this run spent suspended waiting for client answers or
    /// external provider/network calls.
    pub(crate) fn suspended(&self) -> Duration {
        Duration::from_nanos(self.suspended_nanos.load(Ordering::Relaxed))
    }

    /// Runs `work` while pausing the active-execution clock so upstream
    /// provider latency and client waits do not count against the script
    /// timeout budget.
    pub(crate) async fn pause<F: std::future::Future>(&self, work: F) -> F::Output {
        let _pause = Pause {
            started: Instant::now(),
            counter: &self.suspended_nanos,
        };
        work.await
    }

    /// Where the answers to this run's effects arrive, which the route that
    /// takes them keeps while the run lasts.
    #[must_use]
    pub fn answers(&self) -> &Arc<Answers> {
        &self.answers
    }

    /// Sends one event, failing once the reader has gone.
    pub async fn send(&self, event: Event) -> Result<(), Gone> {
        let Some(out) = &self.out else {
            return Ok(());
        };
        out.send(event).await.map_err(|_| Gone)
    }

    /// Sends text for the reader to show.
    pub async fn say(&self, text: impl Into<String>) -> Result<(), Gone> {
        self.send(Event::Output { text: text.into() }).await
    }

    /// Tells the client to run `command` with `data` and goes on without
    /// waiting, for a command whose value the runtime already knows.
    pub async fn effect(&self, command: &str, data: Json) -> Result<(), Gone> {
        self.send(Event::Effect(Effect {
            command: command.to_owned(),
            data,
            answer: None,
        }))
        .await
    }

    /// Asks the client to run `command` with `data` and waits for the value it
    /// sends back through [`Answers::answer`].
    pub async fn ask(&self, command: &str, data: Json) -> Result<String, Gone> {
        if self.out.is_none() {
            return Ok(String::new());
        }
        let Some((ticket, answer)) = self.answers.take() else {
            return Err(Gone);
        };
        let sent = self
            .send(Event::Effect(Effect {
                command: command.to_owned(),
                data,
                answer: Some(ticket),
            }))
            .await;
        if sent.is_err() {
            self.answers.remove(ticket);
            return Err(Gone);
        }
        self.pause(answer).await.map_err(|_| Gone)
    }
}

struct Pause<'a> {
    started: Instant,
    counter: &'a AtomicU64,
}

impl Drop for Pause<'_> {
    fn drop(&mut self) {
        let elapsed = u64::try_from(self.started.elapsed().as_nanos()).unwrap_or(u64::MAX);
        self.counter.fetch_add(elapsed, Ordering::Relaxed);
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
