use utoipa_axum::router::OpenApiRouter;

use std::io;

use serde_json::Value;

use crate::api::error::Error;
use crate::api::state::Shared;
use crate::format::chat::Timestamp;
use crate::store::settings::file::{Settings, SettingsError};
use crate::store::settings::personas;

mod answer;
mod files;
mod forks;
mod messages;
mod metadata;

/// Every route over chats: whole chats, their messages, and what one chat
/// alone is set up with.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .merge(files::routes())
        .merge(forks::routes())
        .merge(messages::routes())
        .merge(metadata::routes())
}

const CARD: &str = "The card's file name without `.png`.";
const CHAT: &str = "The chat's file name without `.jsonl`.";

/// The moment a change is made, which dates new messages and swipes and
/// throttles backups.
fn now() -> Timestamp {
    Timestamp::from_unix_millis(jiff::Timestamp::now().as_millisecond())
}

/// The name the user writes as: the default persona's, else the active one's,
/// else the `username` of the settings, else `User`, which is also the name
/// in a data folder SillyTavern has not yet written its settings into.
fn user_name(shared: &Shared) -> Result<String, Error> {
    let settings = match Settings::read(shared.data()) {
        Err(SettingsError::Io { source, .. }) if source.kind() == io::ErrorKind::NotFound => {
            return Ok("User".to_owned());
        }
        read => read?,
    };
    Ok(personas::default(&settings)
        .or_else(|| personas::active(&settings))
        .map(|persona| persona.name)
        .or_else(|| {
            settings
                .at(&["username"])
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "User".to_owned()))
}
