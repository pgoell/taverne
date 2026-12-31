//! The character's reply: sent, regenerated, swiped or continued, streamed as
//! server-sent events, stopped on demand, and shown without being sent.

mod group;
mod lore;
mod media;
mod run;
mod summary;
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
use crate::extensions::script::quick_replies::triggers;
use crate::format::chat::{self, Chat, NewMessage, Speaker};
use crate::prompt::build::chat_completion::request::prefix::Break;
use crate::provider::backend::Usage;
use crate::provider::error::ProviderError;
use crate::store::chats::Revision;
use media::LeftOut;
pub(crate) use run::ask::{Answered, Asking, generate, interrupt};
pub(crate) use run::raw::{Bare, bare, connected};
pub(crate) use summary::summarize_card;
pub(crate) use turn::COUNTER;
use turn::cast::{Cast, Home};
pub(crate) use turn::chat::caching::{
    PATH as CACHING_PATH, read as read_caching, stabilize_prefix as read_stabilize_prefix,
};
use turn::shown::{Origin, Prompt};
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
    /// The reply was stopped.
    Stopped,
    /// The provider failed; `error` says how.
    Failed,
}

/// The tokens and USD cost a reply was billed for.
#[derive(Clone, Copy, Debug, Serialize, ToSchema)]
#[schema(as = reply::Used)]
pub struct Used {
    /// Every token of the prompt, cached or not.
    pub prompt: u64,
    /// The tokens of the prompt read from the provider's cache.
    pub cached: u64,
    pub completion: u64,
    /// Total USD billed for the reply, when reported or known from model pricing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<f64>,
}

impl Used {
    fn of(usage: Usage) -> Self {
        Self {
            prompt: usage.prompt,
            cached: usage.cached,
            completion: usage.completion,
            cost: usage.cost,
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
pub enum Streamed<'a> {
    Saved(Saved),
    Text(Piece),
    Reasoning(Piece),
    Tools(Called),
    Done(&'a Done),
}

impl Streamed<'_> {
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

/// The chat, when the file still is at `revision`.
fn current(shared: &Shared, home: &Home, chat: &str, revision: &Revision) -> Result<Chat, Error> {
    let opened = shared.chats().open(home.folder(), chat)?;
    if opened.revision != *revision {
        return Err(Error::new(
            Code::Conflict,
            "the chat changed since that revision; read it again",
        ));
    }
    Ok(opened.chat)
}

/// The chat at `revision`, and the user's new message when `asked` sends one.
fn opened(
    shared: &Shared,
    home: &Home,
    chat: &str,
    asked: &Asked,
    revision: &Revision,
) -> Result<(Chat, Option<NewMessage>), Error> {
    let held = current(shared, home, chat, revision)?;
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
/// asked; the reply when it ends, is stopped or fails, so what arrived is kept
/// whichever way it ends. A reader that goes away stops nothing: the reply
/// runs on, goes into the chat, and the change feed tells every device.
///
/// A model nothing names, and a connection with no key or none taverne can
/// reach, end the reply the way the provider's own failures do, in `done`, so
/// the user's message is in the chat as SillyTavern leaves it.
#[utoipa::path(
    post,
    path = "/characters/{card}/chats/{chat}/reply",
    operation_id = "reply",
    tag = "chats",
    params(("card" = String, Path, description = CARD), ("chat" = String, Path, description = CHAT)),
    request_body = Asked,
    responses(
        (status = OK, description = "The reply, as server-sent events.", content_type = "text/event-stream", body = Streamed),
        (status = BAD_REQUEST, description = "No preset is selected, the chat has no message to swipe or continue, or a quiet reply has no instruction.", body = Failure),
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
        .map_err(|busy| busy.into_error("a reply to this chat is under way"))?;
    let slot = Slot {
        replies: Arc::clone(shared.replies()),
        key,
    };
    let mut revision = Revision::new(asked.revision.clone());
    let cast = Cast {
        speaker: card,
        ensemble: None,
        home: None,
    };
    let home = cast.home();
    let (held, mut sent) = opened(&shared, &home, &chat, &asked, &revision)?;
    translate_user_input(&shared, &mut sent).await;
    let mut turn =
        turn::prepare(&shared, &cast, &chat, held, sent, turn::Wanted::of(&asked)).await?;
    let checked = revision.clone();
    if turn.unasked(&shared).is_none() {
        triggers::before_generation(&shared, home.card(), &chat, &mut revision).await;
    }
    if revision != checked {
        let (held, mut sent) = opened(&shared, &home, &chat, &asked, &revision)?;
        translate_user_input(&shared, &mut sent).await;
        turn = turn::prepare(&shared, &cast, &chat, held, sent, turn::Wanted::of(&asked)).await?;
    }
    turn.ready(&shared).await;
    let (out, events) = mpsc::unbounded_channel();
    let mut revision = save_user(&shared, &home, &chat, turn.user.take(), revision, &out).await?;
    triggers::world_info(
        &shared,
        home.card(),
        &chat,
        &turn.automations,
        &mut revision,
    )
    .await;
    let reply = run::Reply {
        shared,
        home,
        chat,
        revision,
        turn,
        stop,
        slot: slot.key().to_owned(),
        aside: false,
        out,
    };
    let after = summary::After::of(&reply);
    tokio::spawn(async move {
        let done = reply.run().await;
        drop(slot);
        if done.index.is_some()
            && let Some(after) = after
        {
            after.run().await;
        }
    });
    let stream = futures_util::stream::unfold(events, |mut events| async move {
        events.recv().await.map(|event| (Ok(event), events))
    });
    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}

async fn translate_user_input(shared: &Shared, sent: &mut Option<NewMessage>) {
    let Some(message) = sent.as_mut() else {
        return;
    };
    if message.text.trim().is_empty() {
        return;
    }
    if let Some(translated) =
        crate::api::routes::provider::extensions::translate::translate_input(shared, &message.text)
            .await
        && translated != message.text
    {
        message.extra.insert(
            crate::extensions::translate::DISPLAY_TEXT.to_owned(),
            Value::from(message.text.clone()),
        );
        message.text = translated;
    }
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
    let (held, sent) = opened(
        &shared,
        &cast.home(),
        &chat,
        &asked,
        &Revision::new(asked.revision.clone()),
    )?;
    let mut turn =
        turn::prepare(&shared, &cast, &chat, held, sent, turn::Wanted::of(&asked)).await?;
    if !turn.names_a_model() {
        return Err(ProviderError::NoModel.into());
    }
    turn.ready(&shared).await;
    Ok(Rendered(StatusCode::OK, Prompt::of(turn)))
}

/// Saves the user's new message, if any, against `revision`, tells the
/// reader with a `saved` event, runs the quick replies of `executeOnUser`,
/// and answers the chat's revision after it.
///
/// Every reply route reaches this one place with the user's message, so this
/// is where SillyTavern's `USER_MESSAGE_RENDERED` happens: the message is in
/// the chat and the reply is still to come.
async fn save_user(
    shared: &Shared,
    home: &Home,
    chat: &str,
    message: Option<NewMessage>,
    revision: Revision,
    out: &mpsc::UnboundedSender<Event>,
) -> Result<Revision, Error> {
    let Some(message) = message else {
        return Ok(revision);
    };
    let (index, mut saved) =
        shared
            .chats()
            .change(home.folder(), chat, &revision, now(), |chat| {
                Ok(chat.append(message))
            })?;
    let event = Streamed::Saved(Saved {
        revision: saved.to_string(),
        index,
    })
    .event();
    let _fresh = out.send(event);
    triggers::user_message(shared, home.card(), chat, &mut saved).await;
    Ok(saved)
}

/// The routes over a chat's reply.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(reply, stop))
        .routes(routes!(prompt))
        .merge(group::routes())
        .merge(summary::routes())
}
