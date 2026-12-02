//! The running summary of a group's chat, under the group chat paths: the
//! same four routes a character's chat has, and the run that follows a round.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use super::{After, Picked, Shown, Who, Written, by_hand, forced, restored, shown_after};
use crate::api::error::{Error, Failure, Json};
use crate::api::routes::characters::groups::GROUP;
use crate::api::routes::chats::CHAT;
use crate::api::routes::chats::answer::{Asked, Rendered};
use crate::api::routes::chats::files::Seen;
use crate::api::routes::chats::reply::group::ensemble;
use crate::api::routes::chats::reply::turn::cast::{Ensemble, Home};
use crate::api::state::Shared;

/// Starts the summary a finished round calls for, on a task of its own: the
/// round's replies are all in the chat by then, and neither they nor the next
/// round of auto mode wait for the model to answer.
///
/// A group chat summarises once a round where a character's chat summarises
/// once a reply. SillyTavern's `onChatEvent` fires on each member's message
/// and then waits for the round to end before it asks, so a round there ends
/// in one summary too.
pub(in crate::api::routes::chats::reply) fn after_round(
    shared: &Shared,
    ensemble: &Ensemble,
    chat: &str,
    model: Option<&str>,
) {
    let after = After {
        shared: shared.clone(),
        who: Who::Group(ensemble.clone()),
        chat: chat.to_owned(),
        model: model.map(str::to_owned),
    };
    let _running = tokio::spawn(after.run());
}

/// The group chat's latest summary, the one its next round is asked with.
#[utoipa::path(
    get,
    path = "/groups/{group}/chats/{chat}/summary",
    operation_id = "showGroupSummary",
    tag = "groups",
    params(("group" = String, Path, description = GROUP), ("chat" = String, Path, description = CHAT)),
    responses(
        (status = OK, description = "The summary.", body = Shown),
        (status = NOT_FOUND, description = "No such group, or no such chat of it.", body = Failure),
    ),
)]
async fn show(
    State(shared): State<Shared>,
    Path((group, chat)): Path<(String, String)>,
) -> Result<Rendered<Shown>, Error> {
    ensemble(&shared, &group, &chat)?;
    Ok(Rendered(
        StatusCode::OK,
        shown_after(&shared, &Home::Group, &chat)?,
    ))
}

/// Summarises the group's chat now, whatever came since the last summary and
/// whatever the settings' source, and answers once the summary is kept.
///
/// The prompt is the one member's the group would hand a quiet turn to, so it
/// carries that member's card.
#[utoipa::path(
    post,
    path = "/groups/{group}/chats/{chat}/summary",
    operation_id = "summarizeGroup",
    tag = "groups",
    params(("group" = String, Path, description = GROUP), ("chat" = String, Path, description = CHAT), Picked),
    responses(
        (status = OK, description = "The new summary.", body = Shown),
        (status = BAD_REQUEST, description = "No model or preset is chosen, or the summary prompt is empty.", body = Failure),
        (status = NOT_FOUND, description = "No such group or chat, or no member of the group has a card.", body = Failure),
        (status = CONFLICT, description = "A summary of this chat is under way, or the chat changed while it was made.", body = Failure),
    ),
)]
async fn force(
    State(shared): State<Shared>,
    Path((group, chat)): Path<(String, String)>,
    Asked(picked): Asked<Picked>,
) -> Result<Rendered<Shown>, Error> {
    let ensemble = ensemble(&shared, &group, &chat)?;
    forced(&shared, Who::Group(ensemble), &chat, picked.model).await
}

/// Writes the summary of a group's chat by hand. It goes on the message
/// before the last, as typing into SillyTavern's summary box puts it there.
#[utoipa::path(
    put,
    path = "/groups/{group}/chats/{chat}/summary",
    operation_id = "writeGroupSummary",
    tag = "groups",
    params(("group" = String, Path, description = GROUP), ("chat" = String, Path, description = CHAT)),
    request_body = Written,
    responses(
        (status = OK, description = "The summary as the chat now holds it.", body = Shown),
        (status = NOT_FOUND, description = "No such group or chat, or the chat has no message.", body = Failure),
        (status = CONFLICT, description = "The chat changed since that revision.", body = Failure),
    ),
)]
async fn write_by_hand(
    State(shared): State<Shared>,
    Path((group, chat)): Path<(String, String)>,
    Json(written): Json<Written>,
) -> Result<Rendered<Shown>, Error> {
    ensemble(&shared, &group, &chat)?;
    by_hand(&shared, &Home::Group, &chat, written)
}

/// Takes the latest summary of a group's chat back, so the one before it goes
/// in again.
#[utoipa::path(
    delete,
    path = "/groups/{group}/chats/{chat}/summary",
    operation_id = "restoreGroupSummary",
    tag = "groups",
    params(("group" = String, Path, description = GROUP), ("chat" = String, Path, description = CHAT), Seen),
    responses(
        (status = OK, description = "The summary that goes in now.", body = Shown),
        (status = NOT_FOUND, description = "No such group or chat, or the chat holds no summary.", body = Failure),
        (status = CONFLICT, description = "The chat changed since that revision.", body = Failure),
    ),
)]
async fn restore(
    State(shared): State<Shared>,
    Path((group, chat)): Path<(String, String)>,
    Asked(seen): Asked<Seen>,
) -> Result<Rendered<Shown>, Error> {
    ensemble(&shared, &group, &chat)?;
    restored(&shared, &Home::Group, &chat, seen)
}

/// The routes over the summary of one group chat.
pub(super) fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new().routes(routes!(show, force, write_by_hand, restore))
}
