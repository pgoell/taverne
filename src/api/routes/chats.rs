use std::fs;
use std::io;
use std::path::PathBuf;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::Deserialize;
use serde_json::Value;
use tracing::error;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::{Code, Error, Failure, Json};
use crate::api::state::Shared;
use crate::chat::Chat;
use crate::store::data_dir::Kind;

/// `chat_metadata.persona`, the avatar of the persona the chat is written
/// with, as SillyTavern's `public/scripts/personas.js` locks it.
const PERSONA: &str = "persona";

/// `chat_metadata.world_info`, the lorebook the chat draws on, the
/// `METADATA_KEY` of SillyTavern's `public/scripts/world-info.js`.
const WORLD: &str = "world_info";

/// Which persona a chat is written with.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = chats::Locked)]
pub struct Locked {
    /// The avatar of a persona, or nothing to leave the chat to the default
    /// persona.
    #[serde(default)]
    pub avatar: Option<String>,
}

/// Which lorebook a chat draws on.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = chats::Linked)]
pub struct Linked {
    /// The name of a lorebook, or nothing to leave the chat without one.
    #[serde(default)]
    pub name: Option<String>,
}

/// Locks a persona to one chat.
///
/// The chat is written with that persona whatever the default and the selected
/// persona are. An avatar no persona has is written as SillyTavern writes it,
/// and the chat falls back to the default persona until a persona has it.
#[utoipa::path(
    put,
    path = "/characters/{card}/chats/{chat}/persona",
    tag = "personas",
    params(
        ("card" = String, Path, description = "The card's file name without `.png`."),
        ("chat" = String, Path, description = "The chat's file name without `.jsonl`."),
    ),
    request_body = Locked,
    responses(
        (status = NO_CONTENT, description = "The persona is locked to the chat."),
        (status = NOT_FOUND, description = "No such chat.", body = Failure),
    ),
)]
async fn lock_persona(
    State(shared): State<Shared>,
    Path((card, chat)): Path<(String, String)>,
    Json(locked): Json<Locked>,
) -> Result<StatusCode, Error> {
    written(
        &shared,
        &card,
        &chat,
        PERSONA,
        locked.avatar.map(Value::from),
    )
}

/// Links a lorebook to one chat.
///
/// The chat draws on that lorebook on top of the card's and the global ones. A
/// name no file has is written as SillyTavern writes it and left out of the
/// prompt.
#[utoipa::path(
    put,
    path = "/characters/{card}/chats/{chat}/world",
    tag = "worlds",
    params(
        ("card" = String, Path, description = "The card's file name without `.png`."),
        ("chat" = String, Path, description = "The chat's file name without `.jsonl`."),
    ),
    request_body = Linked,
    responses(
        (status = NO_CONTENT, description = "The chat is linked."),
        (status = NOT_FOUND, description = "No such chat.", body = Failure),
    ),
)]
async fn link_world(
    State(shared): State<Shared>,
    Path((card, chat)): Path<(String, String)>,
    Json(linked): Json<Linked>,
) -> Result<StatusCode, Error> {
    written(&shared, &card, &chat, WORLD, linked.name.map(Value::from))
}

/// Puts `value` in the chat's `chat_metadata` under `key`, or takes the key
/// out when there is no value.
///
/// The whole file is read and written back through the one chat writer, so
/// that the messages, their order and the escapes SillyTavern wrote reach the
/// file unchanged.
fn written(
    shared: &Shared,
    card: &str,
    chat: &str,
    key: &str,
    value: Option<Value>,
) -> Result<StatusCode, Error> {
    let path = file(shared, card, chat)?;
    let text = fs::read_to_string(&path).map_err(|source| gone(&source))?;
    let mut found = Chat::parse(&text);
    if !found.set_metadata(key, value) {
        return Err(Error::new(
            Code::BadRequest,
            "the chat file holds no header line to set that on",
        ));
    }
    shared.data().write(&path, &mut found.render().as_bytes())?;
    Ok(StatusCode::NO_CONTENT)
}

fn file(shared: &Shared, card: &str, chat: &str) -> Result<PathBuf, Error> {
    let named = format!("{chat}.jsonl");
    Ok(shared.data().file(Kind::Chats, &[card, named.as_str()])?)
}

fn gone(source: &io::Error) -> Error {
    if source.kind() == io::ErrorKind::NotFound {
        return Error::new(Code::NotFound, "no chat of that name for that card");
    }
    error!(reason = %source, "a chat could not be read");
    Error::new(Code::Internal, "the chat could not be read")
}

/// The routes over what one chat alone is set up with.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(lock_persona))
        .routes(routes!(link_world))
}
