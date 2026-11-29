use std::path::PathBuf;

use serde_json::Value;

use crate::store::data_dir::{DataDir, DataDirError, Kind};
use crate::store::settings::file::Settings;

const POWER_USER: &str = "power_user";
const NAMES: &str = "personas";
const DESCRIPTIONS: &str = "persona_descriptions";
const DEFAULT: &str = "default_persona";
const ACTIVE: &str = "user_avatar";

/// The depth a persona with no `depth` of its own goes in at, as
/// `persona_description_depth` in SillyTavern's `public/scripts/power-user.js`
/// (<https://github.com/SillyTavern/SillyTavern/blob/release/public/scripts/power-user.js>).
const DEPTH: i64 = 2;

/// Where a persona's description goes in the prompt. The numbers are
/// `persona_description_positions` of SillyTavern's
/// `public/scripts/power-user.js`
/// (<https://github.com/SillyTavern/SillyTavern/blob/release/public/scripts/power-user.js>).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Position {
    InPrompt,
    /// SillyTavern deprecated this one and still reads settings that hold it.
    AfterChar,
    TopAuthorsNote,
    BottomAuthorsNote,
    AtDepth,
    Nowhere,
    /// A number this version of taverne knows no place for.
    Other(i64),
}

impl Position {
    fn of(number: i64) -> Self {
        match number {
            0 => Self::InPrompt,
            1 => Self::AfterChar,
            2 => Self::TopAuthorsNote,
            3 => Self::BottomAuthorsNote,
            4 => Self::AtDepth,
            9 => Self::Nowhere,
            other => Self::Other(other),
        }
    }
}

/// Who the description comes from when it goes in at a depth. The numbers are
/// `extension_prompt_roles` of SillyTavern's `public/script.js`
/// (<https://github.com/SillyTavern/SillyTavern/blob/release/public/script.js>).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Role {
    System,
    User,
    Assistant,
    /// A number this version of taverne knows no role for.
    Other(i64),
}

impl Role {
    /// Reads the number the settings or a chat's metadata hold.
    pub fn of(number: i64) -> Self {
        match number {
            0 => Self::System,
            1 => Self::User,
            2 => Self::Assistant,
            other => Self::Other(other),
        }
    }

    /// The number this role is stored as. A role taverne knows no name for
    /// answers the number it was read from, so a round trip leaves it alone.
    pub fn number(self) -> i64 {
        match self {
            Self::System => 0,
            Self::User => 1,
            Self::Assistant => 2,
            Self::Other(other) => other,
        }
    }
}

/// A persona: the name the user writes under, the description that goes in the
/// prompt, and where it goes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Persona {
    /// The file name of the picture, which is also the key the settings hold
    /// the persona under.
    pub avatar: String,
    pub name: String,
    pub description: String,
    pub position: Position,
    /// How many messages from the end the description goes in at, for
    /// [`Position::AtDepth`].
    pub depth: i64,
    pub role: Role,
    /// The name of the world info file the persona brings, empty for none.
    pub lorebook: String,
    /// What the user calls the persona in the UI, empty for none.
    pub title: String,
}

impl Persona {
    /// The path of the persona's picture, in the `User Avatars` folder.
    pub fn picture(&self, data: &DataDir) -> Result<PathBuf, DataDirError> {
        data.file(Kind::UserAvatars, &[&self.avatar])
    }
}

/// Every persona of the settings, in the order they are listed in.
pub fn all(settings: &Settings) -> Vec<Persona> {
    let Some(Value::Object(names)) = settings.at(&[POWER_USER, NAMES]) else {
        return Vec::new();
    };
    names
        .iter()
        .map(|(avatar, name)| {
            built(
                avatar,
                name.as_str().unwrap_or_default(),
                settings.at(&[POWER_USER, DESCRIPTIONS, avatar]),
            )
        })
        .collect()
}

/// The persona SillyTavern has selected, `user_avatar`. `None` when it names no
/// listed persona.
pub fn active(settings: &Settings) -> Option<Persona> {
    by_avatar(settings, settings.at(&[ACTIVE])?.as_str()?)
}

/// The persona `default_persona` names, which SillyTavern writes a new chat
/// with. `None` when it is unset or names no listed persona.
pub fn default(settings: &Settings) -> Option<Persona> {
    by_avatar(settings, settings.at(&[POWER_USER, DEFAULT])?.as_str()?)
}

/// The persona a chat is written with: the one locked to the chat by its
/// `chat_metadata.persona`, else the default one, else the selected one.
/// `header` is the chat's first line, as [`crate::chat::parse`] reads it.
pub fn for_chat(settings: &Settings, header: &Value) -> Option<Persona> {
    header
        .get("chat_metadata")
        .and_then(|metadata| metadata.get("persona"))
        .and_then(Value::as_str)
        .and_then(|avatar| by_avatar(settings, avatar))
        .or_else(|| default(settings))
        .or_else(|| active(settings))
}

/// Selects the persona whose picture file is `avatar` and answers it. Writes
/// `user_avatar` and nothing else, as SillyTavern does. Answers `None` and
/// writes nothing when the settings list no such persona.
pub fn set_active(settings: &mut Settings, avatar: &str) -> Option<Persona> {
    let found = by_avatar(settings, avatar)?;
    settings.set(&[ACTIVE], Value::from(found.avatar.as_str()));
    Some(found)
}

fn by_avatar(settings: &Settings, avatar: &str) -> Option<Persona> {
    let name = settings
        .at(&[POWER_USER, NAMES, avatar])?
        .as_str()
        .unwrap_or_default();
    Some(built(
        avatar,
        name,
        settings.at(&[POWER_USER, DESCRIPTIONS, avatar]),
    ))
}

fn built(avatar: &str, name: &str, described: Option<&Value>) -> Persona {
    Persona {
        avatar: avatar.to_owned(),
        name: name.to_owned(),
        description: text(described, "description"),
        position: number(described, "position").map_or(Position::InPrompt, Position::of),
        depth: number(described, "depth").unwrap_or(DEPTH),
        role: number(described, "role").map_or(Role::System, Role::of),
        lorebook: text(described, "lorebook"),
        title: text(described, "title"),
    }
}

fn text(described: Option<&Value>, key: &str) -> String {
    described
        .and_then(|found| found.get(key))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn number(described: Option<&Value>, key: &str) -> Option<i64> {
    described?.get(key)?.as_i64()
}
