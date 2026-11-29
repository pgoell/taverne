//! Running an STscript in a chat, streamed as server-sent events.

use std::convert::Infallible;
use std::sync::Arc;

use axum::extract::{Path, State};
use axum::response::sse::{Event, KeepAlive, Sse};
use futures_util::Stream;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tokio::sync::mpsc;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use super::{CARD, CHAT};
use crate::api::error::{Code, Error, Failure, Json};
use crate::api::state::{Replies, Shared};
use crate::format::chat::{self, Chat, Header};
use crate::prompt::build::context::Inputs;
use crate::prompt::macros::context::variables::Variables;
use crate::prompt::macros::context::{Clock, Context};
use crate::script::commands::registry;
use crate::script::run::effect::{self, Abort, Sink};
use crate::script::run::error::Error as RunError;
use crate::script::run::{Runtime, Setting, Site};
use crate::store::characters::Characters;
use crate::store::chats::Folder;
use crate::store::settings::file::Settings;
use crate::store::settings::personas;
use crate::store::settings::personas::Persona;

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
    tag = "chats",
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
    let key = format!("script/{card}/{chat}");
    let _running = shared
        .replies()
        .start(&key)
        .ok_or_else(|| Error::new(Code::Conflict, "a script is already running in this chat"))?;
    let slot = Slot {
        replies: Arc::clone(shared.replies()),
        key,
    };
    let _card = Characters::new(shared.data().clone()).read(&card)?;
    let held = shared.chats().read(Folder::Card(&card), &chat)?;
    let (out, events) = mpsc::channel(256);
    let run = Run {
        shared,
        card,
        chat,
        script: asked.script,
        out,
    };
    tokio::spawn(async move {
        run.go(held).await;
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

/// One run of one script, from the chat it runs in to the events it sends.
struct Run {
    shared: Shared,
    card: String,
    chat: String,
    script: String,
    out: mpsc::Sender<Event>,
}

impl Run {
    async fn go(self, held: Chat) {
        let (sent, mut events) = mpsc::channel(256);
        let abort = Abort::default();
        let watched = (abort.clone(), self.out.clone());
        let gone = tokio::spawn(async move {
            watched.1.closed().await;
            watched.0.stop("the script's reader went away", true);
        });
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
        let ended = self.script(held, Sink::new(sent), abort).await;
        forwarding.await.ok();
        gone.abort();
        let _last = self.out.send(ended.event()).await;
    }

    /// Runs the script against the chat and saves the two variable stores,
    /// whichever way the run ended.
    async fn script(&self, held: Chat, sink: Sink, abort: Abort) -> Streamed {
        let settings = match self.shared.settings() {
            Ok(settings) => settings,
            Err(error) => return failure(&error.to_string()),
        };
        let context = self.context(&held, &settings);
        let mut variables = Variables::new(
            held.header().and_then(Header::variables),
            settings.variables(),
        );
        let registry = registry();
        let mut runtime = Runtime::new(Setting {
            registry: &registry,
            variables: &mut variables,
            context: &context,
            state: &self.shared,
            sink: &sink,
            abort,
            site: Site {
                card: Some(self.card.clone()),
                chat: self.chat.clone(),
            },
            flags: settings.parser_flags(),
        });
        let ended = runtime.script(&self.script).await;
        let site = runtime.site().clone();
        drop(runtime);
        if let Err(error) = self.keep(&site, &held, &settings, &variables) {
            return failure(&error.to_string());
        }
        match ended {
            Ok(pipe) => Streamed::Done(Done { pipe: pipe.text() }),
            Err(error) => stopped(&error),
        }
    }

    /// The macro context the script's arguments resolve against: the same
    /// values a prompt for this chat would be built from.
    fn context(&self, held: &Chat, settings: &Settings) -> Context {
        let header = Value::Object(
            held.header()
                .map(Header::fields)
                .cloned()
                .unwrap_or_default(),
        );
        let persona = personas::for_chat(settings, &header);
        let card = Characters::new(self.shared.data().clone())
            .read(&self.card)
            .ok()
            .map(|found| found.card);
        let inputs = Inputs {
            card: card.as_ref(),
            persona: persona.as_ref(),
            chat: Some(held),
            chat_id: &self.chat,
            clock: now(),
            random_seed: random(),
            model: "",
            input: "",
        };
        Context {
            rules: settings.macro_rules(),
            user: user_name(settings, persona.as_ref()),
            ..inputs.context()
        }
    }

    /// What this run set or deleted in the chat's own variables, applied to
    /// `chat_metadata.variables` as the file holds it when the run ends; and
    /// likewise for the shared ones in `settings.json`. A variable someone
    /// else wrote while the run went on keeps its value.
    /// The chat is the one `site` names when the run ends, which a rename
    /// in the run may have moved.
    fn keep(
        &self,
        site: &Site,
        held: &Chat,
        settings: &Settings,
        variables: &Variables,
    ) -> Result<(), Error> {
        let before = held
            .header()
            .and_then(Header::variables)
            .cloned()
            .unwrap_or_default();
        if &before != variables.chat() {
            let card = site.card.as_deref().unwrap_or(&self.card);
            self.shared.chats().update_metadata(
                Folder::Card(card),
                &site.chat,
                "variables",
                |now| {
                    let now = now.and_then(Value::as_object).cloned().unwrap_or_default();
                    Some(Value::Object(applied(&before, variables.chat(), now)))
                },
            )?;
        }
        let shared: Map<String, Value> = settings.variables().cloned().unwrap_or_default();
        if &shared != variables.global() {
            Settings::change(self.shared.data(), |settings| {
                let now = settings.variables().cloned().unwrap_or_default();
                settings.set_variables(&applied(&shared, variables.global(), now));
                Ok::<(), Error>(())
            })?;
        }
        Ok(())
    }
}

/// `now` with the keys `after` changed against `before`: those it set, and
/// those it removed.
fn applied(
    before: &Map<String, Value>,
    after: &Map<String, Value>,
    mut now: Map<String, Value>,
) -> Map<String, Value> {
    for (key, value) in after {
        if before.get(key) != Some(value) {
            now.insert(key.clone(), value.clone());
        }
    }
    for key in before.keys() {
        if !after.contains_key(key) {
            now.remove(key);
        }
    }
    now
}

/// The name the user writes under: the chat's persona's, else the settings'
/// `username`, else SillyTavern's own default.
fn user_name(settings: &Settings, persona: Option<&Persona>) -> String {
    persona
        .map(|persona| persona.name.clone())
        .or_else(|| {
            settings
                .at(&["username"])
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "User".to_owned())
}

/// A fresh seed for each run, so every `{{random}}` and every `{{roll}}` in
/// the script's arguments draws afresh.
fn random() -> u64 {
    let mut bytes = [0u8; 8];
    getrandom::getrandom(&mut bytes).expect("the system has a random source");
    u64::from_le_bytes(bytes)
}

/// This moment, in the zone the server runs in, which the time macros read.
fn now() -> Clock {
    let now = jiff::Timestamp::now().to_zoned_datetime(jiff::tz::TimeZone::system());
    Clock {
        now: now.timestamp().as_millisecond(),
        offset: now.offset().seconds() / 60,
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

/// The route that runs a script in a chat.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new().routes(routes!(run))
}
