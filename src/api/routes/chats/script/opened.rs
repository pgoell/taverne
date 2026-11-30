//! The quick replies opening a chat runs.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::Serialize;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::{Error, Failure};
use crate::api::routes::chats::answer::Rendered;
use crate::api::routes::chats::{CARD, CHAT};
use crate::api::state::Shared;
use crate::extensions::script::quick_replies::triggers;
use crate::store::characters::Characters;
use crate::store::chats::Folder;

/// What opening a chat ran.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = script::Opened)]
pub struct Opened {
    /// The quick replies that ran, each as `Set.Label`.
    pub ran: Vec<String>,
}

/// Tells the server that a client opened this chat, and runs what that asks
/// for.
///
/// A client calls this each time it opens a chat. It runs the quick replies
/// of `executeOnChatChange`, which is what SillyTavern's `CHAT_CHANGED`
/// stands for, and before them, on the first chat any client opens, those of
/// `executeOnStartup`: a server has no chat of its own to run a startup
/// script in, and most of what one does needs a chat.
///
/// A run has no client, so its output is dropped and a command that would
/// ask the client for something reads empty rather than waiting. `ran` names
/// the quick replies that had a script to run.
#[utoipa::path(
    post,
    path = "/characters/{card}/chats/{chat}/opened",
    operation_id = "chatOpened",
    tag = "chats",
    params(("card" = String, Path, description = CARD), ("chat" = String, Path, description = CHAT)),
    responses(
        (status = OK, description = "The quick replies that ran.", body = Opened),
        (status = NOT_FOUND, description = "No such card or chat.", body = Failure),
    ),
)]
async fn opened(
    State(shared): State<Shared>,
    Path((card, chat)): Path<(String, String)>,
) -> Result<Rendered<Opened>, Error> {
    let _card = Characters::new(shared.data().clone()).read(&card)?;
    let _held = shared.chats().read(Folder::Card(&card), &chat)?;
    let mut ran = triggers::startup(&shared, Some(&card), &chat).await;
    ran.extend(triggers::chat_changed(&shared, Some(&card), &chat).await);
    Ok(Rendered(StatusCode::OK, Opened { ran }))
}

/// The route a client reports an open chat with.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new().routes(routes!(opened))
}
