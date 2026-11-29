//! The character's reply: sent, regenerated, swiped or continued, streamed as
//! server-sent events, stopped on demand, and shown without being sent.

mod group;
mod lore;
mod media;
mod preset;
mod run;
mod turn;

use std::convert::Infallible;
use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::sse::{Event, KeepAlive, Sse};
use futures_util::Stream;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::mpsc;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use super::answer::Rendered;
use super::messages::attachments::Attached;
use super::messages::filling;
use super::{CARD, CHAT, now};
use crate::api::error::{Code, Error, Failure, Json};
use crate::api::state::{Replies, Shared};
use crate::format::chat::{self, Chat, NewMessage, Speaker};
use crate::prompt::build::chat_completion::message::{Message, Source};
use crate::prompt::build::chat_completion::request::prefix::Break;
use crate::prompt::build::context::Kind as Generation;
use crate::provider::backend::Usage;
use crate::provider::error::ProviderError;
use crate::provider::key::Key;
use crate::provider::openrouter::client::KEY_VAR;
use crate::store::chats::Revision;
use crate::store::settings::secrets::Service;
use media::LeftOut;
pub(crate) use run::ask::{Answered, Asking, generate, interrupt};
pub(crate) use run::raw::{Bare, bare};
use turn::cast::{Cast, Home};
use turn::tools::Called;

/// What the reply does.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, ToSchema)]
#[schema(as = reply::Kind)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Adds `text` as the user's message, when there is any, and a new reply
    /// after it.
    #[default]
    Send,
    /// Replaces the character's last message with a new reply. A chat that
    /// ends on the user's message gets a new reply at its end.
    Regenerate,
    /// Adds a new reply as a swipe of the character's last message, and shows
    /// it.
    Swipe,
    /// Adds more text at the end of the last message.
    Continue,
    /// Writes the user's next message for them. The chat keeps none of it:
    /// `done` carries the text, for the client to send or change.
    Impersonate,
    /// Answers `text`, an instruction that goes last in the prompt, from the
    /// whole chat. The chat keeps neither the instruction nor the answer:
    /// `done` carries the text.
    Quiet,
}

impl Kind {
    /// The generation type SillyTavern names this in `{{lastGenerationType}}`
    /// and in a world info entry's triggers.
    fn trigger(self) -> &'static str {
        match self {
            Self::Send => "normal",
            Self::Regenerate => "regenerate",
            Self::Swipe => "swipe",
            Self::Continue => "continue",
            Self::Impersonate => "impersonate",
            Self::Quiet => "quiet",
        }
    }

    /// The builders' kind of turn, a quiet one answering `instruction`.
    fn generation(self, instruction: &str) -> Generation<'_> {
        match self {
            Self::Send | Self::Regenerate | Self::Swipe => Generation::Normal,
            Self::Continue => Generation::Continue,
            Self::Impersonate => Generation::Impersonate,
            Self::Quiet => Generation::Quiet(instruction),
        }
    }
}

/// A reply to ask for.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = reply::Asked)]
pub struct Asked {
    /// The revision the chat was last read at.
    pub revision: String,
    #[serde(default)]
    pub kind: Kind,
    /// The user's new message, for `send`, where empty sends none; the
    /// instruction, for `quiet`.
    #[serde(default)]
    pub text: String,
    /// The model to ask, over the one the selected preset names.
    #[serde(default)]
    pub model: Option<String>,
    /// What the user's new message carries besides its text, for `send`.
    #[serde(default)]
    pub attachments: Attached,
}

/// The prompt a reply would be asked with, as the provider would get it.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = reply::Prompt)]
pub struct Prompt {
    pub model: String,
    /// The prompt of a text completion turn, as one string. `messages` is
    /// empty then.
    pub text: Option<String>,
    /// The strings a text completion stops at.
    pub stops: Vec<String>,
    pub messages: Vec<Shown>,
    /// What the prompt costs against the preset's budget.
    pub tokens: usize,
    /// The preset prompt the budget ran out on, when it did. The prompt holds
    /// what fitted before it.
    pub exceeded: Option<String>,
    /// The attachments the prompt goes without, and why.
    pub left_out: Vec<LeftOut>,
}

/// One message of the prompt and what put it there.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = reply::Shown)]
pub struct Shown {
    /// `system`, `user` or `assistant`.
    pub role: String,
    /// The name a dialogue example carries, which the provider is not sent.
    pub name: Option<String>,
    pub content: String,
    pub source: Origin,
    pub tokens: usize,
}

/// What put a message in the prompt.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = reply::Origin)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Origin {
    /// A prompt or marker of the preset, by its identifier.
    Prompt {
        identifier: String,
    },
    NewChat,
    NewExampleChat,
    /// One message of a block of the card's dialogue examples.
    Example {
        block: usize,
        message: usize,
    },
    /// A message of the chat, by its index.
    ChatMessage {
        index: usize,
    },
    /// Texts injected `depth` messages from the end of the chat.
    AtDepth {
        depth: i64,
        parts: Vec<String>,
    },
    EmptyUserMessage,
    ContinueNudge,
    /// The message to continue, by its index, sent last.
    ContinuePrefill {
        index: usize,
    },
    AssistantPrefill,
    /// The instruction of a `quiet` reply.
    QuietPrompt,
    /// The tool calls the chat's message keeps, by its index.
    ToolCalls {
        index: usize,
    },
    /// The result of one of them.
    ToolResult {
        index: usize,
    },
}

impl Origin {
    fn of(source: &Source) -> Self {
        match source {
            Source::Prompt(identifier) => Self::Prompt {
                identifier: identifier.clone(),
            },
            Source::NewChat => Self::NewChat,
            Source::NewExampleChat => Self::NewExampleChat,
            Source::Example { block, message } => Self::Example {
                block: *block,
                message: *message,
            },
            Source::ChatMessage(index) => Self::ChatMessage { index: *index },
            Source::AtDepth { depth, parts } => Self::AtDepth {
                depth: *depth,
                parts: parts.clone(),
            },
            Source::EmptyUserMessage => Self::EmptyUserMessage,
            Source::ContinueNudge => Self::ContinueNudge,
            Source::ContinuePrefill(index) => Self::ContinuePrefill { index: *index },
            Source::AssistantPrefill => Self::AssistantPrefill,
            Source::QuietPrompt => Self::QuietPrompt,
            Source::ToolCalls(index) => Self::ToolCalls { index: *index },
            Source::ToolResult(index) => Self::ToolResult { index: *index },
        }
    }
}

impl Shown {
    fn of(message: &Message) -> Self {
        Self {
            role: message.role.as_str().to_owned(),
            name: message.name.clone(),
            content: message.text.clone(),
            source: Origin::of(&message.source),
            tokens: message.tokens,
        }
    }
}

/// The `saved` event: the user's message is in the chat.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = reply::Saved)]
pub struct Saved {
    pub revision: String,
    pub index: usize,
}

/// A `text` or `reasoning` event: the next piece of the reply.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = reply::Piece)]
pub struct Piece {
    pub text: String,
}

/// Why a reply ended.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = reply::Ended)]
#[serde(rename_all = "snake_case")]
pub enum Ended {
    /// The model finished.
    Stop,
    /// The model reached the preset's reply length.
    Length,
    /// The provider refused the content.
    Refused,
    /// The reply was stopped, or its reader went away.
    Stopped,
    /// The provider failed; `error` says how.
    Failed,
}

/// The tokens a reply was billed for.
#[derive(Clone, Copy, Debug, Serialize, ToSchema)]
#[schema(as = reply::Used)]
pub struct Used {
    /// Every token of the prompt, cached or not.
    pub prompt: u64,
    /// The tokens of the prompt read from the provider's cache.
    pub cached: u64,
    pub completion: u64,
}

impl Used {
    fn of(usage: Usage) -> Self {
        Self {
            prompt: usage.prompt,
            cached: usage.cached,
            completion: usage.completion,
        }
    }
}

/// Where the prompt stopped starting with the one the chat sent last, ahead
/// of the deepest cache breakpoint, so the provider could not read the whole
/// cached prefix back.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = reply::CacheBreak)]
pub struct CacheBreak {
    /// The index of the first message that differs.
    pub at: usize,
    /// What put the message there in the earlier prompt.
    pub was: Origin,
    /// What put it there now, nothing when the prompt ends sooner.
    pub now: Option<Origin>,
}

impl CacheBreak {
    fn of(found: Break) -> Self {
        Self {
            at: found.at,
            was: Origin::of(&found.was),
            now: found.now.as_ref().map(Origin::of),
        }
    }
}

/// The `done` event, which ends the stream: the chat as the reply left it.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = reply::Done)]
pub struct Done {
    /// The chat's revision now, which the next change sends.
    pub revision: String,
    /// The index of the message the reply went into, nothing when no text
    /// arrived and the chat is as it was.
    pub index: Option<usize>,
    /// The swipe the reply became, for `swipe`.
    pub swipe: Option<usize>,
    /// The message as the chat file now holds it.
    #[schema(value_type = Option<Object>)]
    pub message: Option<Value>,
    /// The finished text of an `impersonate` or `quiet` reply, which the chat
    /// does not keep.
    pub text: Option<String>,
    pub finish: Ended,
    /// The tokens of every request the reply made, its tool rounds summed.
    pub usage: Option<Used>,
    pub cache_break: Option<CacheBreak>,
    /// What went wrong, with the provider or with saving. What arrived before
    /// it is saved all the same.
    pub error: Option<Error>,
    /// The attachments the prompt went without, and why.
    pub left_out: Vec<LeftOut>,
}

/// One event of a character's reply stream, as the event's data. Its `type` is
/// the event's name, so a client that reads only the data can tell `saved`
/// from `done` and `text` from `reasoning`.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = reply::Streamed)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Streamed {
    Saved(Saved),
    Text(Piece),
    Reasoning(Piece),
    Tools(Called),
    Done(Box<Done>),
}

impl Streamed {
    fn event(&self) -> Event {
        let name = match self {
            Self::Saved(_) => "saved",
            Self::Text(_) => "text",
            Self::Reasoning(_) => "reasoning",
            Self::Tools(_) => "tools",
            Self::Done(_) => "done",
        };
        event(name, self)
    }
}

/// A server-sent event, its data written through [`chat::render`] so a lone
/// surrogate escape reaches the client as SillyTavern wrote it. An object's
/// `type` is the event's name.
fn event(name: &str, data: &impl Serialize) -> Event {
    let mut value = serde_json::to_value(data).unwrap_or(Value::Null);
    if let Value::Object(fields) = &mut value {
        fields.insert("type".to_owned(), Value::from(name));
    }
    Event::default().event(name).data(chat::render(&[value]))
}

/// One chat's hold on its one reply, given back when dropped, however the
/// reply ended.
pub(super) struct Slot {
    replies: Arc<Replies>,
    key: String,
}

impl Slot {
    fn key(&self) -> &str {
        &self.key
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.replies.finish(&self.key);
    }
}

fn key_of(card: &str, chat: &str) -> String {
    format!("{card}/{chat}")
}

/// The chat at the client's revision, and the user's new message when `asked`
/// sends one.
fn opened(
    shared: &Shared,
    home: &Home,
    chat: &str,
    asked: &Asked,
) -> Result<(Chat, Option<NewMessage>), Error> {
    let opened = shared.chats().open(home.folder(), chat)?;
    if opened.revision.as_str() != asked.revision {
        return Err(Error::new(
            Code::Conflict,
            "the chat changed since that revision; read it again",
        ));
    }
    let held = opened.chat;
    if matches!(asked.kind, Kind::Quiet) && asked.text.trim().is_empty() {
        return Err(Error::new(
            Code::BadRequest,
            "a quiet reply needs an instruction in `text`",
        ));
    }
    let sent = match asked.kind {
        Kind::Send if !asked.text.trim().is_empty() || !asked.attachments.is_empty() => {
            let user = filling::user_name(&shared.settings()?, &held);
            let mut message = NewMessage::new(Speaker::User(user), asked.text.clone(), now());
            asked
                .attachments
                .clone()
                .checked(shared)?
                .write(&mut message.extra);
            Some(message)
        }
        _ => None,
    };
    Ok((held, sent))
}

/// Asks for the character's reply and streams it.
///
/// The stream is `text/event-stream`. A `saved` event (`Saved`) comes first
/// when the user's message went into the chat, then `text` and `reasoning`
/// events (`Piece`) as the reply arrives, a `tools` event (`Called`) each
/// time the model's tool calls have run and gone into the chat, then one
/// `done` event (`Done`) once the reply is in the chat. The user's message is saved before the model is
/// asked; the reply when it ends, is stopped, fails, or loses its reader, so
/// what arrived is kept whichever way it ends.
#[utoipa::path(
    post,
    path = "/characters/{card}/chats/{chat}/reply",
    operation_id = "reply",
    tag = "chats",
    params(("card" = String, Path, description = CARD), ("chat" = String, Path, description = CHAT)),
    request_body = Asked,
    responses(
        (status = OK, description = "The reply, as server-sent events.", content_type = "text/event-stream", body = Streamed),
        (status = BAD_REQUEST, description = "No model or preset is chosen, the chat has no message to swipe or continue, or a quiet reply has no instruction.", body = Failure),
        (status = NOT_FOUND, description = "No such card, chat or preset.", body = Failure),
        (status = CONFLICT, description = "The chat changed since that revision, or a reply to it is under way.", body = Failure),
    ),
)]
async fn reply(
    State(shared): State<Shared>,
    Path((card, chat)): Path<(String, String)>,
    Json(asked): Json<Asked>,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, Error> {
    let key = key_of(&card, &chat);
    let stop = shared
        .replies()
        .start(&key)
        .ok_or_else(|| Error::new(Code::Conflict, "a reply to this chat is under way"))?;
    let slot = Slot {
        replies: Arc::clone(shared.replies()),
        key,
    };
    let cast = Cast {
        speaker: card,
        ensemble: None,
        home: None,
    };
    let home = cast.home();
    let (held, sent) = opened(&shared, &home, &chat, &asked)?;
    let mut turn =
        turn::prepare(&shared, &cast, &chat, held, sent, turn::Wanted::of(&asked)).await?;
    let key = key_for(&shared, &turn)?;
    turn.ready(&shared).await;
    let (out, events) = mpsc::channel(64);
    let revision = save_user(
        &shared,
        &home,
        &chat,
        turn.user.take(),
        Revision::new(asked.revision),
        &out,
    )?;
    let reply = run::Reply {
        shared,
        home,
        chat,
        revision,
        turn,
        key,
        stop,
        slot: slot.key().to_owned(),
        out,
    };
    tokio::spawn(async move {
        let _done = reply.run().await;
        drop(slot);
    });
    let stream = futures_util::stream::unfold(events, |mut events| async move {
        events.recv().await.map(|event| (Ok(event), events))
    });
    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}

/// Stops the reply under way. What arrived is saved, and the reply's stream
/// ends with `done` as it ends any other way.
#[utoipa::path(
    delete,
    path = "/characters/{card}/chats/{chat}/reply",
    operation_id = "stopReply",
    tag = "chats",
    params(("card" = String, Path, description = CARD), ("chat" = String, Path, description = CHAT)),
    responses(
        (status = NO_CONTENT, description = "The reply is stopping."),
        (status = NOT_FOUND, description = "No reply to this chat is under way.", body = Failure),
    ),
)]
async fn stop(
    State(shared): State<Shared>,
    Path((card, chat)): Path<(String, String)>,
) -> Result<StatusCode, Error> {
    if shared.replies().stop(&key_of(&card, &chat)) {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(Error::new(
            Code::NotFound,
            "no reply to this chat is under way",
        ))
    }
}

/// The prompt a reply would be asked with, without asking the model or
/// changing the chat: each message with what put it there and what it costs.
#[utoipa::path(
    post,
    path = "/characters/{card}/chats/{chat}/reply/prompt",
    operation_id = "replyPrompt",
    tag = "chats",
    params(("card" = String, Path, description = CARD), ("chat" = String, Path, description = CHAT)),
    request_body = Asked,
    responses(
        (status = OK, description = "The prompt.", body = Prompt),
        (status = BAD_REQUEST, description = "No model or preset is chosen, the chat has no message to swipe or continue, or a quiet reply has no instruction.", body = Failure),
        (status = NOT_FOUND, description = "No such card, chat or preset.", body = Failure),
        (status = CONFLICT, description = "The chat changed since that revision.", body = Failure),
    ),
)]
async fn prompt(
    State(shared): State<Shared>,
    Path((card, chat)): Path<(String, String)>,
    Json(asked): Json<Asked>,
) -> Result<Rendered<Prompt>, Error> {
    let cast = Cast {
        speaker: card,
        ensemble: None,
        home: None,
    };
    let (held, sent) = opened(&shared, &cast.home(), &chat, &asked)?;
    let mut turn =
        turn::prepare(&shared, &cast, &chat, held, sent, turn::Wanted::of(&asked)).await?;
    turn.ready(&shared).await;
    Ok(Rendered(StatusCode::OK, Prompt::of(turn)))
}

impl Prompt {
    fn of(turn: turn::Turn) -> Self {
        let model = turn.request.model.clone();
        let completion = turn.text.as_ref().map(|text| &text.completion);
        Self {
            text: completion.map(|found| found.prompt.clone()),
            stops: completion
                .map(|found| found.samplers.common.stop.clone())
                .unwrap_or_default(),
            tokens: match completion {
                Some(found) => turn::COUNTER.count(&model, &found.prompt),
                None => turn.prompt.iter().map(|message| message.tokens).sum(),
            },
            model,
            messages: turn.prompt.iter().map(Shown::of).collect(),
            exceeded: turn.exceeded,
            left_out: turn.left_out,
        }
    }
}

/// The OpenRouter key `turn` is asked with, which a text completion turn
/// does not need.
fn key_for(shared: &Shared, turn: &turn::Turn) -> Result<Option<Key>, Error> {
    if turn.text.is_some() {
        return Ok(None);
    }
    let (key, _) = shared
        .key(Service::OpenRouter)?
        .ok_or_else(|| ProviderError::NoKey {
            var: KEY_VAR.to_owned(),
        })?;
    Ok(Some(key))
}

/// Saves the user's new message, if any, against `revision`, tells the
/// reader with a `saved` event, and answers the chat's revision after it.
fn save_user(
    shared: &Shared,
    home: &Home,
    chat: &str,
    message: Option<NewMessage>,
    revision: Revision,
    out: &mpsc::Sender<Event>,
) -> Result<Revision, Error> {
    let Some(message) = message else {
        return Ok(revision);
    };
    let (index, saved) = shared
        .chats()
        .change(home.folder(), chat, &revision, now(), |chat| {
            Ok(chat.append(message))
        })?;
    let event = Streamed::Saved(Saved {
        revision: saved.to_string(),
        index,
    })
    .event();
    let _fresh = out.try_send(event);
    Ok(saved)
}

/// The routes over a chat's reply.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(reply, stop))
        .routes(routes!(prompt))
        .merge(group::routes())
}
