//! Running an STscript in a chat, streamed as server-sent events.

/// Answering the effect a run is suspended on.
mod answers;
/// The command registry a command input completes against.
mod commands;
/// The quick replies opening a chat runs.
mod opened;

use std::convert::Infallible;
use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::sync::Arc;

use axum::extract::{Path, State};
use axum::response::sse::{Event, KeepAlive, Sse};
use futures_util::{FutureExt, Stream};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tracing::error;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use super::{CARD, CHAT};
use crate::api::error::{Error, Failure, Json, panic_reason};
use crate::api::state::{Replies, Shared};
use crate::extensions::script::run::effect::{self, Abort, Sink};
use crate::extensions::script::run::error::Error as RunError;
use crate::extensions::script::session::Session;
use crate::format::chat;
use crate::store::characters::Characters;
use crate::store::chats::Folder;

/// A script to run.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = script::Asked)]
pub struct Asked {
    /// The script, as a user would type it into the chat input.
    pub script: String,
}

/// An `output` event: text a command wrote for the client to show.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = script::Output)]
pub struct Output {
    pub text: String,
}

/// An `effect` event: something only the client can do, such as a toast or a
/// dialog. `command` names the command that asked and `data` is what it asked
/// with, in the shape that command's group defines.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = script::Effect)]
pub struct Effect {
    pub command: String,
    #[schema(value_type = Object)]
    pub data: Value,
    /// The ticket a reply carries, when the run waits for one.
    pub answer: Option<u64>,
}

/// The `done` event, which ends the stream: the run finished.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = script::Done)]
pub struct Done {
    /// The value the last command left in the pipe.
    pub pipe: String,
}

/// The `error` event, which ends the stream: the run stopped before its last
/// command.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = script::Failed)]
pub struct Failed {
    pub message: String,
    /// The command that refused, when the failure names one.
    pub command: Option<String>,
    /// The line it stands on, counted from 1.
    pub line: Option<usize>,
    /// The column it stands at, counted from 1.
    pub column: Option<usize>,
    /// Whether `/abort quiet=true` asked for the message to stay hidden.
    pub quiet: bool,
}

/// One event of a script run, as the event's data. Its `type` is the event's
/// name, so a client that reads only the data can tell `done` from `error`.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = script::Streamed)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Streamed {
    Output(Output),
    Effect(Effect),
    Done(Done),
    Error(Failed),
}

impl Streamed {
    fn of(event: effect::Event) -> Self {
        match event {
            effect::Event::Output { text } => Self::Output(Output { text }),
            effect::Event::Effect(asked) => Self::Effect(Effect {
                command: asked.command,
                data: asked.data,
                answer: asked.answer,
            }),
            effect::Event::Done { pipe } => Self::Done(Done { pipe }),
            effect::Event::Error {
                message,
                command,
                line,
                column,
                quiet,
            } => Self::Error(Failed {
                message,
                command,
                line,
                column,
                quiet,
            }),
        }
    }

    fn event(&self) -> Event {
        let name = match self {
            Self::Output(_) => "output",
            Self::Effect(_) => "effect",
            Self::Done(_) => "done",
            Self::Error(_) => "error",
        };
        let mut value = serde_json::to_value(self).unwrap_or(Value::Null);
        if let Value::Object(fields) = &mut value {
            fields.insert("type".to_owned(), Value::from(name));
        }
        Event::default().event(name).data(chat::render(&[value]))
    }
}

/// Runs a script in one chat and streams what it does.
///
/// The stream is `text/event-stream`. An `output` event (`Output`) carries
/// text a command wrote, an `effect` event (`Effect`) something only the
/// client can do, and the stream ends with one `done` event (`Done`) carrying
/// the last command's value, or one `error` event (`Failed`) naming the
/// command, the line and the column the run stopped at. A `/setvar` is saved
/// into the chat's `chat_metadata.variables` and a `/setglobalvar` into
/// `settings.json` once the run ends, whichever way it ends. Closing the
/// stream ends the run.
#[utoipa::path(
    post,
    path = "/characters/{card}/chats/{chat}/script",
    operation_id = "runScript",
    tag = "scripts",
    params(("card" = String, Path, description = CARD), ("chat" = String, Path, description = CHAT)),
    request_body = Asked,
    responses(
        (status = OK, description = "What the script did, as server-sent events.", content_type = "text/event-stream", body = Streamed),
        (status = NOT_FOUND, description = "No such card or chat.", body = Failure),
        (status = CONFLICT, description = "A script is already running in this chat.", body = Failure),
    ),
)]
async fn run(
    State(shared): State<Shared>,
    Path((card, chat)): Path<(String, String)>,
    Json(asked): Json<Asked>,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, Error> {
    let key = key_of(&card, &chat);
    let _running = shared
        .replies()
        .start(&key)
        .map_err(|busy| busy.into_error("a script is already running in this chat"))?;
    let slot = Slot {
        replies: Arc::clone(shared.replies()),
        key: key.clone(),
    };
    let _card = Characters::new(shared.data().clone()).read(&card)?;
    let _held = shared.chats().read(Folder::Card(&card), &chat)?;
    let (out, events) = mpsc::channel(256);
    let run = Run {
        shared,
        card,
        chat,
        key,
        script: asked.script,
        out,
    };
    tokio::spawn(async move {
        run.go().await;
        drop(slot);
    });
    let stream = futures_util::stream::unfold(events, |mut events| async move {
        events.recv().await.map(|event| (Ok(event), events))
    });
    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}

/// One chat's hold on its one script run, given back when dropped.
struct Slot {
    replies: Arc<Replies>,
    key: String,
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.replies.finish(&self.key);
    }
}

struct AbortOnDrop(JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// One run of one script, from the chat it runs in to the events it sends.
struct Run {
    shared: Shared,
    card: String,
    chat: String,
    /// What the chat's one script run is held under, which the answer route
    /// reaches this run's answers by.
    key: String,
    script: String,
    out: mpsc::Sender<Event>,
}

impl Run {
    async fn go(self) {
        let (sent, mut events) = mpsc::channel(256);
        let abort = Abort::default();
        let sink = Sink::new(sent);
        let answers = Arc::clone(sink.answers());
        self.shared
            .replies()
            .asking(&self.key, Arc::clone(&answers));
        let watched = (abort.clone(), self.out.clone(), answers);
        let _watcher = AbortOnDrop(tokio::spawn(async move {
            watched.1.closed().await;
            watched.0.stop("the script's reader went away", true);
            watched.2.close();
        }));
        let forwarding = {
            let out = self.out.clone();
            tokio::spawn(async move {
                while let Some(event) = events.recv().await {
                    if out.send(Streamed::of(event).event()).await.is_err() {
                        break;
                    }
                }
            })
        };
        let ended = panic_as_error_event(self.script(sink, abort)).await;
        forwarding.await.ok();
        let _last = self.out.send(ended.event()).await;
    }

    /// Runs the script against the chat and saves the two variable stores,
    /// whichever way the run ended.
    async fn script(&self, sink: Sink, abort: Abort) -> Streamed {
        let mut session = match Session::open(&self.shared, &self.card, &self.chat) {
            Ok(session) => session,
            Err(error) => return failure(&error.to_string()),
        };
        let ended = session.script(&self.script, &sink, abort).await;
        if let Err(error) = session.keep() {
            return failure(&error.to_string());
        }
        match ended {
            Ok(pipe) => Streamed::Done(Done { pipe: pipe.text() }),
            Err(error) => stopped(&error),
        }
    }
}

async fn panic_as_error_event(running: impl Future<Output = Streamed>) -> Streamed {
    match AssertUnwindSafe(running).catch_unwind().await {
        Ok(ended) => ended,
        Err(panic) => {
            error!(reason = panic_reason(&*panic), "a script run panicked");
            failure("the server failed to finish the run")
        }
    }
}

fn failure(message: &str) -> Streamed {
    Streamed::Error(Failed {
        message: message.to_owned(),
        command: None,
        line: None,
        column: None,
        quiet: false,
    })
}

/// The `error` event a stopped run ends with, with the place the failure
/// names.
fn stopped(error: &RunError) -> Streamed {
    let place = error.position();
    Streamed::Error(Failed {
        message: error.to_string(),
        command: error.spot().map(|spot| spot.command.clone()),
        line: place.map(|(line, _)| line),
        column: place.map(|(_, column)| column),
        quiet: matches!(error, RunError::Aborted { quiet: true, .. }),
    })
}

/// The routes a script needs: running one in a chat, answering the effect a
/// run is suspended on, and the commands a command input completes against.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(run))
        .merge(answers::routes())
        .merge(commands::routes())
        .merge(opened::routes())
}

/// What a chat's one script run is held under, which both the run and the
/// answers to its effects are found by.
fn key_of(card: &str, chat: &str) -> String {
    format!("script/{card}/{chat}")
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// Reads the event's name and its `message`, which is all a reader needs
    /// to tell an ended run from one that never ends.
    fn read(ended: &Streamed) -> (&'static str, Option<String>) {
        match ended {
            Streamed::Done(_) => ("done", None),
            Streamed::Error(failed) => ("error", Some(failed.message.clone())),
            Streamed::Output(_) => ("output", None),
            Streamed::Effect(_) => ("effect", None),
        }
    }

    #[tokio::test]
    async fn a_run_that_panics_ends_with_an_error_event() {
        let ended = panic_as_error_event(async {
            panic!("a command panicked");
        })
        .await;

        assert_eq!(
            read(&ended),
            (
                "error",
                Some("the server failed to finish the run".to_owned())
            ),
            "the run ends, so the stream ends, and the reason stays in the log"
        );
    }

    #[tokio::test]
    async fn a_dropped_watcher_lets_the_stream_end_while_the_reader_waits() {
        let (out, mut events) = mpsc::channel::<Event>(1);
        let watcher = AbortOnDrop(tokio::spawn(async move { out.closed().await }));
        tokio::task::yield_now().await;

        drop(watcher);

        let ended = tokio::time::timeout(Duration::from_secs(5), events.recv()).await;
        assert!(matches!(ended, Ok(None)), "the watcher kept its sender");
    }

    #[tokio::test]
    async fn a_run_that_finishes_ends_with_what_it_answered() {
        let ended = panic_as_error_event(async {
            Streamed::Done(Done {
                pipe: "6".to_owned(),
            })
        })
        .await;

        assert_eq!(read(&ended), ("done", None));
    }
}
