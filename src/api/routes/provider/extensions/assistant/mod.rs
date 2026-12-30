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
use crate::api::error::{Code, Error, Failure, Json, panic_reason};
use crate::api::routes::chats::reply::{COUNTER, connected};
use crate::api::state::Shared;
use crate::format::chat;
use crate::prompt::build::chat_completion::message::{Role as Said, Source};
use crate::provider::backend::{
    Backend, Effort, Event as Arrived, Finish, Message, Request, Role, ToolCall,
};
use crate::provider::chat::connect::Client;
use crate::store::chats::Folder;
use crate::store::worlds;

/// How many rounds of tool calls one answer may make. The request after the
/// last may call none, so the answer ends in text.
const ROUNDS: usize = 12;

/// Minimum output token budget: proposals carry full card fields, which a chat
/// preset's reply length is often too short for.
const LENGTH: u32 = 4096;

/// Minimum output token budget when reasoning is enabled so thinking tokens
/// do not starve structured tool calls.
const REASONING_LENGTH: u32 = 8192;

/// Upper bound on sampling temperature for reliable tool-call JSON.
const MAX_ASSISTANT_TEMP: f64 = 0.7;

/// Minimum token budget for trimming long assistant histories; larger presets
/// expand the budget to `openai_max_context - max_tokens`, while small chat
/// defaults (such as 4095) never shrink the assistant below this floor.
const MIN_CONTEXT_BUDGET: usize = 32_000;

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
    /// The group id of the group chat the user has open, which "this group"
    /// means.
    #[serde(default)]
    pub group: Option<String>,
    /// The chat name the user has open for `card` or `group`, which "this
    /// chat" means.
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
    if !asked
        .messages
        .iter()
        .any(|line| !line.text.trim().is_empty())
    {
        return Err(Error::new(Code::BadRequest, "ask the assistant something"));
    }
    let (client, mut request) = connected(&shared, asked.model.clone(), lines(&shared, &asked))?;
    prepare_request(&shared, &client, &mut request);
    trim_history(&shared, &mut request);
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

/// Removes RP-tuned preset overrides that degrade structured tool calling
/// (high temperature, repetition penalties, logit biases, web search plugins)
/// and ensures sufficient output tokens for full card/lorebook proposals.
fn prepare_request(shared: &Shared, client: &Client, request: &mut Request) {
    request.tools = tools::offered();
    request.web_search = false;
    request.logit_bias.clear();
    if let Some(temp) = request.sampling.temperature
        && temp > MAX_ASSISTANT_TEMP
    {
        request.sampling.temperature = Some(MAX_ASSISTANT_TEMP);
    }
    request.sampling.repetition_penalty = None;
    request.sampling.frequency_penalty = None;
    request.sampling.presence_penalty = None;
    let reasoning = client.reasoning_active(request)
        || (shared.model_reasons(&request.model)
            && request.reasoning.and_then(|r| r.effort) != Some(Effort::None));
    let floor = if reasoning { REASONING_LENGTH } else { LENGTH };
    let length = request.sampling.max_tokens.unwrap_or(0).max(floor);
    request.sampling.max_tokens = Some(length);
}

/// Trims oldest conversation turns when a long assistant session exceeds the
/// larger of [`MIN_CONTEXT_BUDGET`] and the active preset's available context
/// (`openai_max_context - max_tokens`).
fn trim_history(shared: &Shared, request: &mut Request) {
    if request.messages.len() <= 2 {
        return;
    }
    let reply_reserve = request.sampling.max_tokens.unwrap_or(LENGTH) as usize;
    let context = areas::prompts::active_context_limit(shared).unwrap_or(0);
    let budget = context
        .saturating_sub(reply_reserve)
        .max(MIN_CONTEXT_BUDGET);
    let count = |message: &Message| COUNTER.count(&request.model, &message.content);
    let mut total: usize = request.messages.iter().map(count).sum();
    while total > budget && request.messages.len() > 2 {
        let removed = request.messages.remove(1);
        total = total.saturating_sub(count(&removed));
    }
}

/// The system prompt, naming the character, group, chat, lorebook and active
/// setup the user has open, followed by the conversation.
fn lines(shared: &Shared, asked: &Asked) -> Vec<(Said, String, Source)> {
    let system = build_system(shared, asked);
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

fn build_system(shared: &Shared, asked: &Asked) -> String {
    let mut system = SYSTEM.to_owned();
    let mut context = Vec::new();
    if let Some(card) = &asked.card {
        match areas::characters::card_context(shared, card) {
            Some((name, linked_world)) => {
                let mut line = format!(
                    "The user has the character {name:?} open, card id {card:?}. \"This character\" means that one."
                );
                if !linked_world.is_empty() {
                    line.push_str(&format!(" Its linked lorebook is {linked_world:?}."));
                }
                context.push(line);
            }
            None => context.push(format!(
                "The user's link named card id {card:?}, which no longer exists."
            )),
        }
    }
    if let Some(group) = &asked.group
        && let Some((name, members)) = areas::characters::group_context(shared, group)
    {
        context.push(format!(
            "The user has the group {name:?} open, group id {group:?}, members {members:?}. \"This group\" means that one."
        ));
    }
    if let Some(chat) = &asked.chat {
        let folder = if asked.group.is_some() {
            Some(Folder::Group)
        } else {
            asked.card.as_deref().map(Folder::Card)
        };
        let mut line = if asked.group.is_some() {
            format!(
                "The user has the group chat {chat:?} open. \"This chat\" means that one; use read_group_chat to inspect it."
            )
        } else {
            format!(
                "The user has the chat {chat:?} open. \"This chat\" means that one; use read_chat to inspect its summary and recent messages."
            )
        };
        if let Some(bound) = folder.and_then(|f| areas::characters::chat_world(shared, f, chat)) {
            line.push_str(&format!(" This chat's bound lorebook is {bound:?}."));
        }
        context.push(line);
    }
    if let Some(world) = &asked.world {
        context.push(format!(
            "The user has the lorebook {world:?} open. \"This lorebook\" means that one."
        ));
    }
    if let Some(preset) = areas::prompts::active_preset_name(shared) {
        context.push(format!("Active chat completion preset: {preset:?}."));
    }
    if let Ok(settings) = shared.settings() {
        let global = worlds::global(&settings);
        if !global.is_empty() {
            context.push(format!("Globally active lorebooks: {global:?}."));
        }
    }
    if !context.is_empty() {
        system.push_str("\n\n");
        system.push_str(&context.join("\n"));
    }
    system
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
        let mut wrote = false;
        for round in 0..=ROUNDS {
            self.request.may_call = round < ROUNDS;
            let turn = match self.read_round(wrote).await {
                RoundOutcome::Done(turn) => turn,
                RoundOutcome::Error(failed) => return Some(failed),
                RoundOutcome::Closed => return None,
            };
            wrote |= !turn.text.is_empty();
            if turn.calls.is_empty() {
                if turn.finish == Some(Finish::Refused) && turn.text.is_empty() {
                    return Some(Streamed::failure("The model refused to answer."));
                }
                return Some(Streamed::Done {});
            }
            if round == ROUNDS {
                return Some(Streamed::failure(
                    "The assistant reached its tool-call limit before finishing.",
                ));
            }
            let truncated = turn.finish == Some(Finish::Length);
            self.call(turn.text, turn.calls, truncated).await?;
        }
        Some(Streamed::Done {})
    }

    async fn read_round(&self, wrote: bool) -> RoundOutcome {
        let mut events = match self.client.reply(&self.request).await {
            Ok(events) => events,
            Err(refused) => return RoundOutcome::Error(Streamed::failure(refused.to_string())),
        };
        let mut text = String::new();
        let mut calls = Vec::new();
        let mut finish = None;
        while let Some(event) = events.next().await {
            let piece = match event {
                Ok(Arrived::Text(piece)) => piece,
                Ok(Arrived::Reasoning(piece)) => {
                    if self
                        .send(Streamed::Reasoning(Text { text: piece }))
                        .await
                        .is_none()
                    {
                        return RoundOutcome::Closed;
                    }
                    continue;
                }
                Ok(Arrived::ToolCalls(called)) => {
                    calls = called;
                    continue;
                }
                Ok(Arrived::Finish(reason)) => {
                    finish = Some(reason);
                    continue;
                }
                Ok(Arrived::Usage(_)) => continue,
                Err(failed) => return RoundOutcome::Error(Streamed::failure(failed.to_string())),
            };
            let gap = if text.is_empty() && wrote { "\n\n" } else { "" };
            text.push_str(&piece);
            if self
                .send(Streamed::Text(Text {
                    text: format!("{gap}{piece}"),
                }))
                .await
                .is_none()
            {
                return RoundOutcome::Closed;
            }
        }
        RoundOutcome::Done(RoundTurn {
            text,
            calls,
            finish,
        })
    }

    /// Runs the calls of one round and adds them and their results to the
    /// request.
    async fn call(&mut self, text: String, calls: Vec<ToolCall>, truncated: bool) -> Option<()> {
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
                    let reason = if truncated && reason.starts_with("the arguments are no JSON") {
                        format!(
                            "{reason}. Your output hit the max token limit; split large updates into smaller proposals."
                        )
                    } else {
                        reason
                    };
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

struct RoundTurn {
    text: String,
    calls: Vec<ToolCall>,
    finish: Option<Finish>,
}

enum RoundOutcome {
    Done(RoundTurn),
    Error(Streamed),
    Closed,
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
