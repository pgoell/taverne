/// The pictures, videos, sounds and files a message carries.
pub(super) mod attachments;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use super::answer::{Asked, Rendered};
use super::files::Seen;
use super::{CARD, CHAT, now};
use crate::api::error::{Error, Failure, Json};
use crate::api::state::Shared;
use crate::format::chat::{Chat, NewMessage, Speaker};
use crate::store::chats::{ChatError, Revision};

/// A message to add at the end of a chat.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = chats::Posted)]
pub struct Posted {
    /// The revision the chat was last read at.
    pub revision: String,
    /// The name it is sent under.
    pub name: String,
    /// Whether the user sent it, rather than the character.
    #[serde(default)]
    pub is_user: bool,
    pub text: String,
    /// Whether to keep it out of the prompt.
    #[serde(default)]
    pub hidden: bool,
    /// What it carries besides its text.
    #[serde(default)]
    pub attachments: attachments::Attached,
}

/// A message's new text.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = chats::Edited)]
pub struct Edited {
    pub revision: String,
    pub text: String,
}

/// Whether a message is kept out of the prompt.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = chats::Hidden)]
pub struct Hidden {
    pub revision: String,
    pub hidden: bool,
}

/// The text of a new swipe.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = chats::Swiped)]
pub struct Swiped {
    pub revision: String,
    pub text: String,
}

/// Which swipe a message shows.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = chats::Picked)]
pub struct Picked {
    pub revision: String,
    pub swipe: usize,
}

/// The chat's revision after a change, which the next change sends.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = chats::Changed)]
pub struct Changed {
    pub revision: String,
}

/// The chat's revision after a change, and the index of what it added.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = chats::Added)]
pub struct Added {
    pub revision: String,
    /// The new message's index, or the new swipe's.
    pub index: usize,
}

const INDEX: &str = "The message's index, counted from 0 after the header.";

/// Makes `edit` to the chat, against revision `seen`.
fn changed<T>(
    shared: &Shared,
    card: &str,
    chat: &str,
    seen: String,
    edit: impl FnOnce(&mut Chat) -> Result<T, ChatError>,
) -> Result<(T, String), Error> {
    let (answer, revision) =
        shared
            .chats()
            .change(card, chat, &Revision::new(seen), now(), edit)?;
    Ok((answer, revision.to_string()))
}

fn found(done: bool, index: usize) -> Result<(), ChatError> {
    done.then_some(()).ok_or(ChatError::NoMessage(index))
}

/// Adds a message at the end of a chat.
#[utoipa::path(
    post,
    path = "/characters/{card}/chats/{chat}/messages",
    operation_id = "appendMessage",
    tag = "chats",
    params(("card" = String, Path, description = CARD), ("chat" = String, Path, description = CHAT)),
    request_body = Posted,
    responses(
        (status = CREATED, description = "The message is added.", body = Added),
        (status = NOT_FOUND, description = "No such chat.", body = Failure),
        (status = CONFLICT, description = "The chat changed since that revision.", body = Failure),
    ),
)]
async fn append(
    State(shared): State<Shared>,
    Path((card, chat)): Path<(String, String)>,
    Json(posted): Json<Posted>,
) -> Result<Rendered<Added>, Error> {
    let speaker = if posted.is_user {
        Speaker::User(posted.name)
    } else {
        Speaker::Character(posted.name)
    };
    let mut message = NewMessage::new(speaker, posted.text, now());
    message.hidden = posted.hidden;
    posted
        .attachments
        .checked(&shared)?
        .write(&mut message.extra);
    let (index, revision) = changed(&shared, &card, &chat, posted.revision, |held| {
        Ok(held.append(message))
    })?;
    Ok(Rendered(StatusCode::CREATED, Added { revision, index }))
}

/// Replaces a message's text, and the text of the swipe it shows.
#[utoipa::path(
    put,
    path = "/characters/{card}/chats/{chat}/messages/{index}",
    operation_id = "editMessage",
    tag = "chats",
    params(("card" = String, Path, description = CARD), ("chat" = String, Path, description = CHAT), ("index" = usize, Path, description = INDEX)),
    request_body = Edited,
    responses(
        (status = OK, description = "The message is changed.", body = Changed),
        (status = NOT_FOUND, description = "No such chat or message.", body = Failure),
        (status = CONFLICT, description = "The chat changed since that revision.", body = Failure),
    ),
)]
async fn edit(
    State(shared): State<Shared>,
    Path((card, chat, index)): Path<(String, String, usize)>,
    Json(edited): Json<Edited>,
) -> Result<Rendered<Changed>, Error> {
    let ((), revision) = changed(&shared, &card, &chat, edited.revision, |held| {
        found(held.edit(index, &edited.text), index)
    })?;
    Ok(Rendered(StatusCode::OK, Changed { revision }))
}

/// Deletes a message. The messages after it move up by one.
#[utoipa::path(
    delete,
    path = "/characters/{card}/chats/{chat}/messages/{index}",
    operation_id = "deleteMessage",
    tag = "chats",
    params(("card" = String, Path, description = CARD), ("chat" = String, Path, description = CHAT), ("index" = usize, Path, description = INDEX), Seen),
    responses(
        (status = OK, description = "The message is gone.", body = Changed),
        (status = NOT_FOUND, description = "No such chat or message.", body = Failure),
        (status = CONFLICT, description = "The chat changed since that revision.", body = Failure),
    ),
)]
async fn delete(
    State(shared): State<Shared>,
    Path((card, chat, index)): Path<(String, String, usize)>,
    Asked(seen): Asked<Seen>,
) -> Result<Rendered<Changed>, Error> {
    let ((), revision) = changed(&shared, &card, &chat, seen.revision, |held| {
        found(held.delete(index), index)
    })?;
    Ok(Rendered(StatusCode::OK, Changed { revision }))
}

/// Keeps a message out of the prompt, or lets it back in.
///
/// The message stays in the chat and on screen, as SillyTavern's hide leaves
/// it.
#[utoipa::path(
    put,
    path = "/characters/{card}/chats/{chat}/messages/{index}/hidden",
    operation_id = "hideMessage",
    tag = "chats",
    params(("card" = String, Path, description = CARD), ("chat" = String, Path, description = CHAT), ("index" = usize, Path, description = INDEX)),
    request_body = Hidden,
    responses(
        (status = OK, description = "The message is hidden or shown.", body = Changed),
        (status = NOT_FOUND, description = "No such chat or message.", body = Failure),
        (status = CONFLICT, description = "The chat changed since that revision.", body = Failure),
    ),
)]
async fn hide(
    State(shared): State<Shared>,
    Path((card, chat, index)): Path<(String, String, usize)>,
    Json(hidden): Json<Hidden>,
) -> Result<Rendered<Changed>, Error> {
    let ((), revision) = changed(&shared, &card, &chat, hidden.revision, |held| {
        found(held.set_hidden(index, hidden.hidden), index)
    })?;
    Ok(Rendered(StatusCode::OK, Changed { revision }))
}

/// Adds a swipe to a character's message. The message still shows the swipe
/// it showed; picking the new one shows it.
#[utoipa::path(
    post,
    path = "/characters/{card}/chats/{chat}/messages/{index}/swipes",
    operation_id = "addSwipe",
    tag = "chats",
    params(("card" = String, Path, description = CARD), ("chat" = String, Path, description = CHAT), ("index" = usize, Path, description = INDEX)),
    request_body = Swiped,
    responses(
        (status = CREATED, description = "The swipe is added.", body = Added),
        (status = BAD_REQUEST, description = "The message is not one SillyTavern swipes.", body = Failure),
        (status = NOT_FOUND, description = "No such chat or message.", body = Failure),
        (status = CONFLICT, description = "The chat changed since that revision.", body = Failure),
    ),
)]
async fn add_swipe(
    State(shared): State<Shared>,
    Path((card, chat, index)): Path<(String, String, usize)>,
    Json(swiped): Json<Swiped>,
) -> Result<Rendered<Added>, Error> {
    let (swipe, revision) = changed(&shared, &card, &chat, swiped.revision, |held| {
        found(held.message(index).is_some(), index)?;
        held.add_swipe(index, &swiped.text, now())
            .ok_or(ChatError::NoSwipe(index))
    })?;
    Ok(Rendered(
        StatusCode::CREATED,
        Added {
            revision,
            index: swipe,
        },
    ))
}

/// Shows one of a message's swipes.
#[utoipa::path(
    put,
    path = "/characters/{card}/chats/{chat}/messages/{index}/swipe",
    operation_id = "pickSwipe",
    tag = "chats",
    params(("card" = String, Path, description = CARD), ("chat" = String, Path, description = CHAT), ("index" = usize, Path, description = INDEX)),
    request_body = Picked,
    responses(
        (status = OK, description = "The message shows that swipe.", body = Changed),
        (status = BAD_REQUEST, description = "No such swipe.", body = Failure),
        (status = NOT_FOUND, description = "No such chat or message.", body = Failure),
        (status = CONFLICT, description = "The chat changed since that revision.", body = Failure),
    ),
)]
async fn pick_swipe(
    State(shared): State<Shared>,
    Path((card, chat, index)): Path<(String, String, usize)>,
    Json(picked): Json<Picked>,
) -> Result<Rendered<Changed>, Error> {
    let ((), revision) = changed(&shared, &card, &chat, picked.revision, |held| {
        found(held.message(index).is_some(), index)?;
        held.pick_swipe(index, picked.swipe)
            .then_some(())
            .ok_or(ChatError::NoSwipe(index))
    })?;
    Ok(Rendered(StatusCode::OK, Changed { revision }))
}

/// The routes over the messages of one chat.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(append))
        .routes(routes!(edit, delete))
        .routes(routes!(hide))
        .routes(routes!(add_swipe))
        .routes(routes!(pick_swipe))
}
