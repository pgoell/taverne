use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use super::answer::Rendered;
use super::messages::Changed;
use super::{CARD, CHAT, now};
use crate::api::error::{Error, Failure, Json};
use crate::api::state::Shared;
use crate::format::chat::Header;
use crate::prompt::injection::note;
use crate::prompt::injection::prompts::Place;
use crate::store::chats::{ChatError, Folder, Opened, Revision};
use crate::store::settings::personas::Role;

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
    linked_world(&shared, card.as_str(), &chat, linked.name.as_deref())
}

/// Links a lorebook to one chat (character or group), removing the key when
/// `name` is absent or empty.
pub(crate) fn linked_world<'a>(
    shared: &Shared,
    folder: impl Into<Folder<'a>>,
    chat: &str,
    name: Option<&str>,
) -> Result<StatusCode, Error> {
    let value = name
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(Value::from);
    shared.chats().set_metadata(folder, chat, WORLD, value)?;
    Ok(StatusCode::NO_CONTENT)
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
    show_on(&shared, &card, &chat, background.name.as_deref())?;
    Ok(StatusCode::NO_CONTENT)
}

/// Shows the chat on the background `name`, or on the shared one when it is
/// `None`, as [`lock_background`] does. An extension that makes a background
/// locks it through this, so one place writes the CSS `url()` SillyTavern
/// reads.
pub(crate) fn show_on(
    shared: &Shared,
    card: &str,
    chat: &str,
    name: Option<&str>,
) -> Result<(), Error> {
    let url = name.map(|name| {
        Value::from(format!(
            "url(\"backgrounds/{}\")",
            encode_uri_component(name)
        ))
    });
    written(shared, card, chat, BACKGROUND, url)?;
    Ok(())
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

/// The author's note of one chat, the five keys
/// `public/scripts/extensions/authors-note.js` keeps in `chat_metadata`. A
/// read answers the note the prompt builder would use: the chat's own keys
/// over the defaults in `extension_settings.note`.
#[derive(Debug, Deserialize, Serialize, ToSchema)]
#[schema(as = chats::Note)]
pub struct Note {
    /// `note_prompt`: the text, with its macros left unresolved.
    pub prompt: String,
    /// `note_interval`: the note goes in every this many messages the persona
    /// sends. Zero or less turns it off, and one puts it in every turn.
    pub interval: i64,
    /// `note_position`: 0 after the main prompt, 1 in the chat `depth`
    /// messages from the end, 2 before the main prompt, -1 nowhere.
    pub position: i64,
    /// `note_depth`: how many messages from the end it goes in at, for
    /// position 1.
    pub depth: i64,
    /// `note_role`: whose turn it goes in as, for position 1: 0 system, 1
    /// user, 2 assistant.
    pub role: i64,
}

impl From<&note::Note> for Note {
    fn from(held: &note::Note) -> Self {
        Self {
            prompt: held.text.clone(),
            interval: held.interval,
            position: held.place.number(),
            depth: held.depth,
            role: held.role.number(),
        }
    }
}

impl From<Note> for note::Note {
    fn from(sent: Note) -> Self {
        Self {
            text: sent.prompt,
            interval: sent.interval,
            place: Place::of(sent.position),
            depth: sent.depth,
            role: Role::of(sent.role),
        }
    }
}

/// A new author's note for a chat.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = chats::Noted)]
pub struct Noted {
    /// The revision the chat was last read at.
    pub revision: String,
    #[serde(flatten)]
    pub note: Note,
}

/// The author's note `opened` is read with, which is the one its next reply
/// would carry.
pub(crate) fn note_of(shared: &Shared, opened: &Opened) -> Result<Note, Error> {
    let settings = shared.settings()?;
    Ok(Note::from(&note::Note::read(
        opened.chat.header().and_then(Header::metadata),
        &settings,
    )))
}

/// Writes `sent` into the `chat_metadata` of `chat`, at the revision it names.
pub(crate) fn noted<'a>(
    shared: &Shared,
    folder: impl Into<Folder<'a>>,
    chat: &str,
    sent: Noted,
) -> Result<Rendered<Changed>, Error> {
    let seen = Revision::new(sent.revision);
    let note = note::Note::from(sent.note);
    let (_, revision) = shared.chats().change(folder, chat, &seen, now(), |held| {
        let Some(metadata) = held.metadata_mut() else {
            return Err(ChatError::NoHeader(chat.to_owned()));
        };
        note.write(metadata);
        Ok(())
    })?;
    Ok(Rendered(
        StatusCode::OK,
        Changed {
            revision: revision.to_string(),
        },
    ))
}

/// Sets the author's note of one chat.
///
/// The note goes in the prompt every `interval` messages the persona sends,
/// where `position` says and, in the chat, at `depth` as `role`. It is written
/// under SillyTavern's own five `chat_metadata` keys, so SillyTavern reads the
/// same note back.
#[utoipa::path(
    put,
    path = "/characters/{card}/chats/{chat}/note",
    operation_id = "setChatNote",
    tag = "chats",
    params(("card" = String, Path, description = CARD), ("chat" = String, Path, description = CHAT)),
    request_body = Noted,
    responses(
        (status = OK, description = "The chat's revision after the change.", body = Changed),
        (status = NOT_FOUND, description = "No such chat.", body = Failure),
        (status = CONFLICT, description = "The chat changed since that revision.", body = Failure),
    ),
)]
async fn set_note(
    State(shared): State<Shared>,
    Path((card, chat)): Path<(String, String)>,
    Json(sent): Json<Noted>,
) -> Result<Rendered<Changed>, Error> {
    noted(&shared, card.as_str(), &chat, sent)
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
        .routes(routes!(set_note))
}
