//! The assistant: a conversation with the model a chat replies through, which
//! reads the app with tools and proposes changes the user applies or not.

/// The areas of the app the assistant reads and proposes changes to.
mod areas;
/// What the assistant proposes, and writing what the user keeps of it.
pub mod change;
/// The conversation, kept for every device.
mod conversation;
/// The fields of a proposal: their kinds, the diff and the check at apply time.
mod fields;
/// The tools of every area, and running one.
mod tools;

use std::convert::Infallible;
use std::panic::AssertUnwindSafe;

use axum::extract::State;
use axum::response::sse::{Event, KeepAlive, Sse};
use futures_util::{FutureExt, Stream, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::mpsc;
use tracing::error;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use self::change::Proposal;
use self::tools::Refusal;
use crate::api::error::{Error, Failure, Json, panic_reason};
use crate::api::routes::chats::reply::connected;
use crate::api::state::Shared;
use crate::format::chat;
use crate::prompt::build::chat_completion::message::{Role as Said, Source};
use crate::provider::backend::{Backend, Event as Arrived, Message, Request, Role, ToolCall};
use crate::provider::chat::connect::Client;

/// How many rounds of tool calls one answer may make. The request after the
/// last may call none, so the answer ends in text.
const ROUNDS: usize = 8;

/// The fewest tokens an answer may run to: a proposal carries whole card
/// fields, which a chat preset's reply length is too short for.
const LENGTH: u32 = 4096;

const SYSTEM: &str = include_str!("system.md");

/// Who wrote a message of the conversation.
#[derive(Clone, Copy, Debug, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
#[schema(as = assistant::Speaker)]
pub enum Speaker {
    User,
    Assistant,
}

/// One message of the conversation so far.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = assistant::Said)]
#[serde(deny_unknown_fields)]
pub struct Line {
    pub role: Speaker,
    pub text: String,
}

/// What the assistant is asked.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = assistant::Asked)]
#[serde(deny_unknown_fields)]
pub struct Asked {
    /// The conversation, oldest first, ending in the user's message.
    pub messages: Vec<Line>,
    /// The card id of the character the user has open, which "this
    /// character" means.
    #[serde(default)]
    pub card: Option<String>,
    /// The chat name the user has open for `card`, which "this chat" means.
    #[serde(default)]
    pub chat: Option<String>,
    /// The lorebook name the user has open, which "this lorebook" means.
    #[serde(default)]
    pub world: Option<String>,
    /// The model to ask, over the one the chat replies with.
    #[serde(default)]
    pub model: Option<String>,
}

/// A `text` event: the next piece of the assistant's answer.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = assistant::Text)]
pub struct Text {
    pub text: String,
}

/// A `tool` event: a call the assistant made.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = assistant::Called)]
pub struct Called {
    pub name: String,
    /// What it did, for the user, such as "Read Bea".
    pub shown: String,
    /// Why it failed, when it did. The model was told and may try again.
    pub error: Option<String>,
}

/// The `error` event, which ends the stream.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = assistant::Failed)]
pub struct Failed {
    pub message: String,
}

/// One event of an answer. The stream ends with one `done` or one `error`.
/// Its `type` is the event's name, so a client that reads only the data can
/// tell one from another.
#[derive(Debug, Serialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
#[schema(as = assistant::Streamed)]
pub enum Streamed {
    Text(Text),
    /// The model's reasoning, apart from its answer.
    Reasoning(Text),
    Tool(Called),
    Proposal(Proposal),
    Done {},
    Error(Failed),
}

impl Streamed {
    fn event(&self) -> Event {
        let name = match self {
            Self::Text(_) => "text",
            Self::Reasoning(_) => "reasoning",
            Self::Tool(_) => "tool",
            Self::Proposal(_) => "proposal",
            Self::Done {} => "done",
            Self::Error(_) => "error",
        };
        let value = serde_json::to_value(self).unwrap_or(Value::Null);
        Event::default().event(name).data(chat::render(&[value]))
    }

    fn failure(message: impl Into<String>) -> Self {
        Self::Error(Failed {
            message: message.into(),
        })
    }
}

/// Asks the assistant, which answers with the model and connection a chat
/// replies through.
///
/// The stream is `text/event-stream`. `text` events carry the answer as it
/// arrives, `tool` events the calls it makes to read the app, and a
/// `proposal` event a change it proposes, which nothing writes until the user
/// applies it through `POST /api/assistant/apply`. The stream ends with one
/// `done` event, or one `error` event. Closing the stream stops the answer.
#[utoipa::path(
    post,
    path = "/assistant",
    operation_id = "askAssistant",
    tag = "assistant",
    request_body = Asked,
    responses(
        (status = OK, description = "The answer, as server-sent events.", content_type = "text/event-stream", body = Streamed),
        (status = BAD_REQUEST, description = "No key, no model or no preset to answer with.", body = Failure),
    ),
)]
async fn ask(
    State(shared): State<Shared>,
    Json(asked): Json<Asked>,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, Error> {
    let (client, request) = connected(&shared, asked.model.clone(), lines(&shared, &asked))?;
    let (out, events) = mpsc::channel(256);
    let talk = Talk {
        shared,
        client,
        request,
        out,
    };
    tokio::spawn(talk.go());
    let stream = futures_util::stream::unfold(events, |mut events| async move {
        events.recv().await.map(|event| (Ok(event), events))
    });
    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}

/// The system prompt, naming the character the user has open, then the
/// conversation.
fn lines(shared: &Shared, asked: &Asked) -> Vec<(Said, String, Source)> {
    let mut system = SYSTEM.to_owned();
    if let Some(card) = &asked.card {
        let name = areas::characters::name_of(shared, card).unwrap_or_default();
        system.push_str(&format!(
            "\n\nThe user has the character {name:?} open, card id {card:?}. \"This character\" means that one.",
        ));
    }
    if let Some(chat) = &asked.chat {
        system.push_str(&format!(
            "\nThe user has the chat {chat:?} open. \"This chat\" means that one; use read_chat to inspect its summary and recent messages.",
        ));
    }
    if let Some(world) = &asked.world {
        system.push_str(&format!(
            "\nThe user has the lorebook {world:?} open. \"This lorebook\" means that one.",
        ));
    }
    std::iter::once((Said::System, system, Source::QuietPrompt))
        .chain(asked.messages.iter().map(|line| {
            let role = match line.role {
                Speaker::User => Said::User,
                Speaker::Assistant => Said::Assistant,
            };
            (role, line.text.clone(), Source::QuietPrompt)
        }))
        .collect()
}

/// One answer under way.
struct Talk {
    shared: Shared,
    client: Client,
    request: Request,
    out: mpsc::Sender<Event>,
}

impl Talk {
    async fn go(mut self) {
        let out = self.out.clone();
        let ended = match AssertUnwindSafe(self.rounds()).catch_unwind().await {
            Ok(ended) => ended,
            Err(panic) => {
                error!(
                    reason = panic_reason(&*panic),
                    "an assistant answer panicked"
                );
                Some(Streamed::failure("the server failed to finish the answer"))
            }
        };
        if let Some(ended) = ended {
            let _gone = out.send(ended.event()).await;
        }
    }

    /// Asks round after round until the model calls no tool. Answers the
    /// event that ends the stream, or `None` once the reader is gone.
    async fn rounds(&mut self) -> Option<Streamed> {
        self.request.tools = tools::offered();
        let length = self.request.sampling.max_tokens.unwrap_or(0).max(LENGTH);
        self.request.sampling.max_tokens = Some(length);
        let mut wrote = false;
        for round in 0..=ROUNDS {
            self.request.may_call = round < ROUNDS;
            let mut events = match self.client.reply(&self.request).await {
                Ok(events) => events,
                Err(refused) => return Some(Streamed::failure(refused.to_string())),
            };
            let mut text = String::new();
            let mut calls = Vec::new();
            while let Some(event) = events.next().await {
                let piece = match event {
                    Ok(Arrived::Text(piece)) => piece,
                    Ok(Arrived::Reasoning(piece)) => {
                        self.send(Streamed::Reasoning(Text { text: piece })).await?;
                        continue;
                    }
                    Ok(Arrived::ToolCalls(called)) => {
                        calls = called;
                        continue;
                    }
                    Ok(Arrived::Finish(_) | Arrived::Usage(_)) => continue,
                    Err(failed) => return Some(Streamed::failure(failed.to_string())),
                };
                let gap = if text.is_empty() && wrote { "\n\n" } else { "" };
                text.push_str(&piece);
                self.send(Streamed::Text(Text {
                    text: format!("{gap}{piece}"),
                }))
                .await?;
            }
            wrote |= !text.is_empty();
            if calls.is_empty() {
                return Some(Streamed::Done {});
            }
            self.call(text, calls).await?;
        }
        Some(Streamed::Done {})
    }

    /// Runs the calls of one round and adds them and their results to the
    /// request.
    async fn call(&mut self, text: String, calls: Vec<ToolCall>) -> Option<()> {
        let mut asked = Message::text(Role::Assistant, text);
        asked.tool_calls = calls.clone();
        self.request.messages.push(asked);
        for call in calls {
            let result = match tools::run(&self.shared, &call.name, &call.arguments) {
                Ok(mut ran) => {
                    if let Some(mut proposal) = ran.proposal.take() {
                        proposal.id = fields::fresh_id();
                        self.send(Streamed::Proposal(proposal)).await?;
                    }
                    self.send(Streamed::Tool(Called {
                        name: call.name.clone(),
                        shown: ran.shown,
                        error: None,
                    }))
                    .await?;
                    ran.result.to_string()
                }
                Err(Refusal(reason)) => {
                    self.send(Streamed::Tool(Called {
                        name: call.name.clone(),
                        shown: call.name.replace('_', " "),
                        error: Some(reason.clone()),
                    }))
                    .await?;
                    format!("Error: {reason}")
                }
            };
            let mut answer = Message::text(Role::Tool, result);
            answer.tool_call_id = Some(call.id);
            self.request.messages.push(answer);
        }
        Some(())
    }

    /// Sends `streamed`, answering `None` once the reader is gone.
    async fn send(&self, streamed: Streamed) -> Option<()> {
        self.out.send(streamed.event()).await.ok()
    }
}

/// The assistant's routes.
pub fn routes(max_upload: Option<usize>) -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(ask))
        .routes(routes!(change::apply))
        .routes(routes!(conversation::read, conversation::save))
        .layer(crate::api::guard::body_limit(
            2 * conversation::LARGEST,
            max_upload,
        ))
}
