use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::Deserialize;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use super::key_of;
use crate::api::error::{Code, Error, Failure, Json};
use crate::api::routes::chats::{CARD, CHAT};
use crate::api::state::Shared;

/// The value an effect was waiting for.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = script::Answered)]
pub struct Answered {
    /// What the client did: the text `/input` was given, the label `/buttons`
    /// was pressed on, the handle `/loader-show` handed out. An empty text is
    /// a cancelled dialog, which is what SillyTavern's commands return for
    /// one.
    pub value: String,
}

const TICKET: &str = "The `answer` ticket of the `effect` event the run is waiting on.";

/// Hands the suspended run the value its effect was waiting for.
///
/// A run that sent an `effect` event carrying an `answer` ticket is suspended
/// until this route brings the value back, which it then hands the next
/// command in the pipe. The client that reads the run's stream is the client
/// that answers: the answer reaches the run of the chat in the path, and
/// closing that stream ends the run instead.
///
/// An answer to a ticket the run has already moved past, to a run that has
/// ended, or to a chat running no script at all, is `not_found` and is
/// dropped rather than given to the wrong command.
#[utoipa::path(
    post,
    path = "/characters/{card}/chats/{chat}/script/answers/{ticket}",
    operation_id = "answerScriptEffect",
    tag = "scripts",
    params(
        ("card" = String, Path, description = CARD),
        ("chat" = String, Path, description = CHAT),
        ("ticket" = u64, Path, description = TICKET),
    ),
    request_body = Answered,
    responses(
        (status = NO_CONTENT, description = "The run took the value and went on."),
        (status = NOT_FOUND, description = "No run is waiting on that ticket.", body = Failure),
    ),
)]
async fn answer(
    State(shared): State<Shared>,
    Path((card, chat, ticket)): Path<(String, String, u64)>,
    Json(answered): Json<Answered>,
) -> Result<StatusCode, Error> {
    if shared
        .replies()
        .answer(&key_of(&card, &chat), ticket, answered.value)
    {
        return Ok(StatusCode::NO_CONTENT);
    }
    Err(Error::new(
        Code::NotFound,
        "no script in this chat is waiting on that ticket",
    ))
}

/// The route that answers the effect a run is suspended on.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new().routes(routes!(answer))
}
