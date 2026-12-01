use axum::extract::{Path, State};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use super::filling::Place;
use super::{
    Added, Changed, Edited, Hidden, INDEX, Picked, Posted, Swiped, add_swipe_in, append_to,
    delete_in, edit_in, hide_in, pick_swipe_in,
};
use crate::api::error::{Code, Error, Failure, Json};
use crate::api::routes::characters::groups::{GROUP, holding};
use crate::api::routes::chats::CHAT;
use crate::api::routes::chats::answer::{Asked, Rendered};
use crate::api::routes::chats::files::Seen;
use crate::api::state::Shared;
use crate::store::chats::Folder;

/// Adds a message at the end of a group's chat. A member's message names the
/// member's card file as its `avatar`.
#[utoipa::path(
    post,
    path = "/groups/{group}/chats/{chat}/messages",
    tag = "groups",
    operation_id = "appendGroupMessage",
    params(("group" = String, Path, description = GROUP), ("chat" = String, Path, description = CHAT)),
    request_body = Posted,
    responses(
        (status = CREATED, description = "The message is added.", body = Added),
        (status = BAD_REQUEST, description = "Its `avatar` is not a member's, or the user's message names one, or an attachment is not there.", body = Failure),
        (status = NOT_FOUND, description = "No such group, or no such chat of it.", body = Failure),
        (status = CONFLICT, description = "The chat changed since that revision.", body = Failure),
    ),
)]
async fn append(
    State(shared): State<Shared>,
    Path((group, chat)): Path<(String, String)>,
    Json(posted): Json<Posted>,
) -> Result<Rendered<Added>, Error> {
    let held = holding(&shared, &group, &chat)?;
    if let Some(avatar) = &posted.avatar {
        if posted.is_user {
            return Err(Error::new(
                Code::BadRequest,
                "the user's message names no member",
            ));
        }
        if !held.members().contains(&avatar.as_str()) {
            return Err(Error::new(
                Code::BadRequest,
                format!("{avatar:?} is not a member of the group {group:?}"),
            ));
        }
    }
    append_to(&shared, Place::Group(&held), &chat, posted)
}

/// Replaces the text of a message in a group's chat, and the text of the
/// swipe it shows.
///
/// A translation the message carried in `extra.display_text` goes with the
/// text it translated, as it does for a character's chat.
#[utoipa::path(
    put,
    path = "/groups/{group}/chats/{chat}/messages/{index}",
    tag = "groups",
    operation_id = "editGroupMessage",
    params(("group" = String, Path, description = GROUP), ("chat" = String, Path, description = CHAT), ("index" = usize, Path, description = INDEX)),
    request_body = Edited,
    responses(
        (status = OK, description = "The message is changed.", body = Changed),
        (status = NOT_FOUND, description = "No such group, chat of it, or message.", body = Failure),
        (status = CONFLICT, description = "The chat changed since that revision.", body = Failure),
    ),
)]
async fn edit(
    State(shared): State<Shared>,
    Path((group, chat, index)): Path<(String, String, usize)>,
    Json(edited): Json<Edited>,
) -> Result<Rendered<Changed>, Error> {
    let held = holding(&shared, &group, &chat)?;
    edit_in(&shared, Place::Group(&held), &chat, index, edited)
}

/// Deletes a message from a group's chat. The messages after it move up by
/// one.
#[utoipa::path(
    delete,
    path = "/groups/{group}/chats/{chat}/messages/{index}",
    tag = "groups",
    operation_id = "deleteGroupMessage",
    params(("group" = String, Path, description = GROUP), ("chat" = String, Path, description = CHAT), ("index" = usize, Path, description = INDEX), Seen),
    responses(
        (status = OK, description = "The message is gone.", body = Changed),
        (status = NOT_FOUND, description = "No such group, chat of it, or message.", body = Failure),
        (status = CONFLICT, description = "The chat changed since that revision.", body = Failure),
    ),
)]
async fn delete(
    State(shared): State<Shared>,
    Path((group, chat, index)): Path<(String, String, usize)>,
    Asked(seen): Asked<Seen>,
) -> Result<Rendered<Changed>, Error> {
    holding(&shared, &group, &chat)?;
    delete_in(&shared, Folder::Group, &chat, index, seen)
}

/// Keeps a message of a group's chat out of the prompt, or lets it back in.
#[utoipa::path(
    put,
    path = "/groups/{group}/chats/{chat}/messages/{index}/hidden",
    tag = "groups",
    operation_id = "hideGroupMessage",
    params(("group" = String, Path, description = GROUP), ("chat" = String, Path, description = CHAT), ("index" = usize, Path, description = INDEX)),
    request_body = Hidden,
    responses(
        (status = OK, description = "The message is hidden or shown.", body = Changed),
        (status = NOT_FOUND, description = "No such group, chat of it, or message.", body = Failure),
        (status = CONFLICT, description = "The chat changed since that revision.", body = Failure),
    ),
)]
async fn hide(
    State(shared): State<Shared>,
    Path((group, chat, index)): Path<(String, String, usize)>,
    Json(hidden): Json<Hidden>,
) -> Result<Rendered<Changed>, Error> {
    holding(&shared, &group, &chat)?;
    hide_in(&shared, Folder::Group, &chat, index, hidden)
}

/// Adds a swipe to a member's message in a group's chat. The message still
/// shows the swipe it showed; picking the new one shows it.
#[utoipa::path(
    post,
    path = "/groups/{group}/chats/{chat}/messages/{index}/swipes",
    tag = "groups",
    operation_id = "addGroupSwipe",
    params(("group" = String, Path, description = GROUP), ("chat" = String, Path, description = CHAT), ("index" = usize, Path, description = INDEX)),
    request_body = Swiped,
    responses(
        (status = CREATED, description = "The swipe is added.", body = Added),
        (status = BAD_REQUEST, description = "The message is not one SillyTavern swipes.", body = Failure),
        (status = NOT_FOUND, description = "No such group, chat of it, or message.", body = Failure),
        (status = CONFLICT, description = "The chat changed since that revision.", body = Failure),
    ),
)]
async fn add_swipe(
    State(shared): State<Shared>,
    Path((group, chat, index)): Path<(String, String, usize)>,
    Json(swiped): Json<Swiped>,
) -> Result<Rendered<Added>, Error> {
    holding(&shared, &group, &chat)?;
    add_swipe_in(&shared, Folder::Group, &chat, index, swiped)
}

/// Shows one of the swipes of a message in a group's chat.
#[utoipa::path(
    put,
    path = "/groups/{group}/chats/{chat}/messages/{index}/swipe",
    tag = "groups",
    operation_id = "pickGroupSwipe",
    params(("group" = String, Path, description = GROUP), ("chat" = String, Path, description = CHAT), ("index" = usize, Path, description = INDEX)),
    request_body = Picked,
    responses(
        (status = OK, description = "The message shows that swipe.", body = Changed),
        (status = BAD_REQUEST, description = "No such swipe.", body = Failure),
        (status = NOT_FOUND, description = "No such group, chat of it, or message.", body = Failure),
        (status = CONFLICT, description = "The chat changed since that revision.", body = Failure),
    ),
)]
async fn pick_swipe(
    State(shared): State<Shared>,
    Path((group, chat, index)): Path<(String, String, usize)>,
    Json(picked): Json<Picked>,
) -> Result<Rendered<Changed>, Error> {
    let held = holding(&shared, &group, &chat)?;
    pick_swipe_in(&shared, Place::Group(&held), &chat, index, picked)
}

/// The routes over the messages of one group chat.
pub(super) fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(append))
        .routes(routes!(edit, delete))
        .routes(routes!(hide))
        .routes(routes!(add_swipe))
        .routes(routes!(pick_swipe))
}
