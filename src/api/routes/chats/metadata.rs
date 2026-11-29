use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::Deserialize;
use serde_json::Value;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::{Error, Failure, Json};
use crate::api::state::Shared;

/// `chat_metadata.persona`, the avatar of the persona the chat is written
/// with, as SillyTavern's `public/scripts/personas.js` locks it.
const PERSONA: &str = "persona";

/// `chat_metadata.world_info`, the lorebook the chat draws on, the
/// `METADATA_KEY` of SillyTavern's `public/scripts/world-info.js`.
const WORLD: &str = "world_info";

/// `chat_metadata.custom_background`, the CSS `url()` of the background the
/// chat is shown on, the `BG_METADATA_KEY` of SillyTavern's
/// `public/scripts/backgrounds.js`
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/backgrounds.js#L14>).
const BACKGROUND: &str = "custom_background";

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
    operation_id = "lockChatPersona",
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
    operation_id = "linkChatWorld",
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

/// Which background a chat is shown on.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = chats::Background)]
pub struct Background {
    /// The file name of a background, or nothing to show the chat on the
    /// background every chat is shown on.
    #[serde(default)]
    pub name: Option<String>,
}

/// Locks a background to one chat.
///
/// The chat is shown on that background whatever the background of the other
/// chats is. It is written as SillyTavern writes it, a CSS `url()` of the file
/// under `backgrounds/`, so SillyTavern shows the same one.
#[utoipa::path(
    put,
    path = "/characters/{card}/chats/{chat}/background",
    operation_id = "lockChatBackground",
    tag = "backgrounds",
    params(
        ("card" = String, Path, description = "The card's file name without `.png`."),
        ("chat" = String, Path, description = "The chat's file name without `.jsonl`."),
    ),
    request_body = Background,
    responses(
        (status = NO_CONTENT, description = "The background is locked to the chat."),
        (status = NOT_FOUND, description = "No such chat.", body = Failure),
    ),
)]
async fn lock_background(
    State(shared): State<Shared>,
    Path((card, chat)): Path<(String, String)>,
    Json(background): Json<Background>,
) -> Result<StatusCode, Error> {
    let url = background.name.map(|name| {
        Value::from(format!(
            "url(\"backgrounds/{}\")",
            encode_uri_component(&name)
        ))
    });
    written(&shared, &card, &chat, BACKGROUND, url)
}

/// `text` as JavaScript's `encodeURIComponent` writes it, which is how
/// SillyTavern's `getBackgroundPath` puts a file name in the URL
/// (<https://tc39.es/ecma262/#sec-encodeuricomponent-uricomponent>).
fn encode_uri_component(text: &str) -> String {
    const KEPT: &[u8] = b"-_.!~*'()";
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || KEPT.contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn written(
    shared: &Shared,
    card: &str,
    chat: &str,
    key: &str,
    value: Option<Value>,
) -> Result<StatusCode, Error> {
    shared.chats().set_metadata(card, chat, key, value)?;
    Ok(StatusCode::NO_CONTENT)
}

/// The routes over what one chat alone is set up with.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(lock_persona))
        .routes(routes!(link_world))
        .routes(routes!(lock_background))
}
