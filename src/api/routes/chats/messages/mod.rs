/// The pictures, videos, sounds and files a message carries.
pub(super) mod attachments;
/// The macros of a greeting and of what the user writes.
pub(in crate::api::routes) mod filling;
/// The same changes to the messages of a group's chat.
mod group;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use super::answer::{Asked, Rendered};
use super::{CARD, CHAT, now};
use crate::api::error::{Code, Error, Failure, Json};
use crate::api::state::Shared;
use crate::extensions::translate::DISPLAY_TEXT;
use crate::format::chat::{Chat, NewMessage, Speaker};
use crate::store::characters::Characters;
use crate::store::chats::{ChatError, Folder, Revision};
use filling::{Filling, Place};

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
    /// The card file of the group member who sent it. Only a message a
    /// member sends in a group chat names one.
    #[serde(default)]
    pub avatar: Option<String>,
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

/// Query parameters for deleting one message or rewinding from an index onward.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct Remove {
    /// The revision the chat was last read at.
    pub revision: String,
    /// When true, deletes this message and every message after it.
    #[serde(default)]
    pub from: bool,
}

const INDEX: &str = "The message's index, counted from 0 after the header.";

/// Makes `edit` to the chat in `folder`, against revision `seen`.
fn changed<T>(
    shared: &Shared,
    folder: Folder<'_>,
    chat: &str,
    seen: String,
    edit: impl FnOnce(&mut Chat) -> Result<T, ChatError>,
) -> Result<(T, String), Error> {
    let (answer, revision) =
        shared
            .chats()
            .change(folder, chat, &Revision::new(seen), now(), edit)?;
    Ok((answer, revision.to_string()))
}

fn found(done: bool, index: usize) -> Result<(), ChatError> {
    done.then_some(()).ok_or(ChatError::NoMessage(index))
}

/// Adds a message at the end of a chat.
///
/// A message the user sends has its macros resolved, as SillyTavern resolves
/// them in what the user sends.
#[utoipa::path(
    post,
    path = "/characters/{card}/chats/{chat}/messages",
    operation_id = "appendMessage",
    tag = "chats",
    params(("card" = String, Path, description = CARD), ("chat" = String, Path, description = CHAT)),
    request_body = Posted,
    responses(
        (status = CREATED, description = "The message is added.", body = Added),
        (status = BAD_REQUEST, description = "It names a group member, or an attachment that is not there.", body = Failure),
        (status = NOT_FOUND, description = "No such chat.", body = Failure),
        (status = CONFLICT, description = "The chat changed since that revision.", body = Failure),
    ),
)]
async fn append(
    State(shared): State<Shared>,
    Path((card, chat)): Path<(String, String)>,
    Json(posted): Json<Posted>,
) -> Result<Rendered<Added>, Error> {
    if posted.avatar.is_some() {
        return Err(Error::new(
            Code::BadRequest,
            "only a message in a group chat names the member who sent it",
        ));
    }
    append_to(&shared, Place::Card(&card), &chat, posted)
}

fn append_to(
    shared: &Shared,
    place: Place<'_>,
    chat: &str,
    posted: Posted,
) -> Result<Rendered<Added>, Error> {
    let speaker = if posted.is_user {
        Speaker::User(posted.name)
    } else {
        Speaker::Character(posted.name)
    };
    let mut message = NewMessage::new(speaker, posted.text, now());
    message.hidden = posted.hidden;
    message.avatar = posted.avatar;
    posted
        .attachments
        .checked(shared)?
        .write(&mut message.extra);
    let settings = shared.settings()?;
    let characters = Characters::new(shared.data().clone());
    let (index, revision) = changed(shared, place.folder(), chat, posted.revision, |held| {
        if message.speaker.is_user() {
            let mut filling = Filling::of_speaker(
                &settings,
                &characters,
                place,
                message.avatar.as_deref(),
                held,
                chat,
            );
            message.text = filling.fill(&message.text);
            filling.keep(held);
        }
        Ok(held.append(message))
    })?;
    Ok(Rendered(StatusCode::CREATED, Added { revision, index }))
}

/// Replaces a message's text, and the text of the swipe it shows.
///
/// The new text has its macros resolved, as SillyTavern's edit resolves them.
/// A translation the message carried in `extra.display_text` goes, because it
/// translates text the message no longer holds, and the chat would show it
/// instead of the edit; SillyTavern's own `translateMessageEdit` drops it the
/// same way.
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
    edit_in(&shared, Place::Card(&card), &chat, index, edited)
}

fn edit_in(
    shared: &Shared,
    place: Place<'_>,
    chat: &str,
    index: usize,
    edited: Edited,
) -> Result<Rendered<Changed>, Error> {
    let settings = shared.settings()?;
    let characters = Characters::new(shared.data().clone());
    let ((), revision) = changed(shared, place.folder(), chat, edited.revision, |held| {
        let mut filling = Filling::of_message(&settings, &characters, place, held, chat, index);
        let text = filling.fill(&edited.text);
        found(held.edit(index, &text), index)?;
        let _ = held.set_extra_key(index, DISPLAY_TEXT, None);
        filling.keep(held);
        Ok(())
    })?;
    Ok(Rendered(StatusCode::OK, Changed { revision }))
}

/// Deletes a message, or rewinds the chat from that index onward when `from=true`.
#[utoipa::path(
    delete,
    path = "/characters/{card}/chats/{chat}/messages/{index}",
    operation_id = "deleteMessage",
    tag = "chats",
    params(("card" = String, Path, description = CARD), ("chat" = String, Path, description = CHAT), ("index" = usize, Path, description = INDEX), Remove),
    responses(
        (status = OK, description = "The message is gone.", body = Changed),
        (status = NOT_FOUND, description = "No such chat or message.", body = Failure),
        (status = CONFLICT, description = "The chat changed since that revision.", body = Failure),
    ),
)]
async fn delete(
    State(shared): State<Shared>,
    Path((card, chat, index)): Path<(String, String, usize)>,
    Asked(remove): Asked<Remove>,
) -> Result<Rendered<Changed>, Error> {
    delete_in(&shared, Folder::Card(&card), &chat, index, remove)
}

fn delete_in(
    shared: &Shared,
    folder: Folder<'_>,
    chat: &str,
    index: usize,
    remove: Remove,
) -> Result<Rendered<Changed>, Error> {
    let ((), revision) = changed(shared, folder, chat, remove.revision, |held| {
        if !remove.from {
            return found(held.delete(index), index);
        }
        if index >= held.len() {
            return Err(ChatError::NoMessage(index));
        }
        while held.len() > index {
            let _ = held.delete(held.len() - 1);
        }
        Ok(())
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
    hide_in(&shared, Folder::Card(&card), &chat, index, hidden)
}

fn hide_in(
    shared: &Shared,
    folder: Folder<'_>,
    chat: &str,
    index: usize,
    hidden: Hidden,
) -> Result<Rendered<Changed>, Error> {
    let ((), revision) = changed(shared, folder, chat, hidden.revision, |held| {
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
    add_swipe_in(&shared, Folder::Card(&card), &chat, index, swiped)
}

fn add_swipe_in(
    shared: &Shared,
    folder: Folder<'_>,
    chat: &str,
    index: usize,
    swiped: Swiped,
) -> Result<Rendered<Added>, Error> {
    let (swipe, revision) = changed(shared, folder, chat, swiped.revision, |held| {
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
///
/// A greeting picked on the chat's first message has its macros resolved, as
/// SillyTavern resolves them when it shows that message.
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
    pick_swipe_in(&shared, Place::Card(&card), &chat, index, picked)
}

fn pick_swipe_in(
    shared: &Shared,
    place: Place<'_>,
    chat: &str,
    index: usize,
    picked: Picked,
) -> Result<Rendered<Changed>, Error> {
    let settings = shared.settings()?;
    let characters = Characters::new(shared.data().clone());
    let ((), revision) = changed(shared, place.folder(), chat, picked.revision, |held| {
        found(held.message(index).is_some(), index)?;
        held.pick_swipe(index, picked.swipe)
            .then_some(())
            .ok_or(ChatError::NoSwipe(index))?;
        if index == 0 {
            Filling::of_message(&settings, &characters, place, held, chat, 0).fill_greeting(held);
        }
        Ok(())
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
        .merge(group::routes())
}
