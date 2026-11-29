use std::io;
use std::path::PathBuf;

use serde_json::Value;

use crate::store::data_dir::{DataDir, DataDirError, Kind};
use crate::store::settings::file::{Settings, SettingsError};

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
    /// The place the settings' `position` number names.
    pub fn of(number: i64) -> Self {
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

    /// The number the settings hold the place as.
    pub fn number(self) -> i64 {
        match self {
            Self::InPrompt => 0,
            Self::AfterChar => 1,
            Self::TopAuthorsNote => 2,
            Self::BottomAuthorsNote => 3,
            Self::AtDepth => 4,
            Self::Nowhere => 9,
            Self::Other(other) => other,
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
    /// The role the settings' `role` number names.
    pub fn of(number: i64) -> Self {
        match number {
            0 => Self::System,
            1 => Self::User,
            2 => Self::Assistant,
            other => Self::Other(other),
        }
    }

    /// The number the settings hold the role as.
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

impl Default for Persona {
    /// What SillyTavern's persona editor starts a persona off with: no text
    /// anywhere, the description in the prompt, and the depth and role a
    /// description that goes in at a depth takes.
    fn default() -> Self {
        Self {
            avatar: String::new(),
            name: String::new(),
            description: String::new(),
            position: Position::InPrompt,
            depth: DEPTH,
            role: Role::System,
            lorebook: String::new(),
            title: String::new(),
        }
    }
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

/// The name a new chat writes the user under: the default persona's, else
/// the active one's, else the `username` of the settings, else `User`, which
/// is also the name in a data folder SillyTavern has not yet written its
/// settings into.
pub fn user_name(data: &DataDir) -> Result<String, SettingsError> {
    let settings = match Settings::read(data) {
        Err(SettingsError::Io { source, .. }) if source.kind() == io::ErrorKind::NotFound => {
            return Ok("User".to_owned());
        }
        read => read?,
    };
    Ok(default(&settings)
        .or_else(|| active(&settings))
        .map(|persona| persona.name)
        .or_else(|| {
            settings
                .at(&["username"])
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "User".to_owned()))
}

/// The persona a chat is written with: the one locked to the chat by its
/// `chat_metadata.persona`, else the default one, else the selected one.
/// `header` is the chat's first line, as [`crate::format::chat::parse`] reads it.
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

/// Writes `persona` into the settings, under its own [`Persona::avatar`], over
/// a persona of that avatar if there is one. The name goes in `personas` and
/// the rest in `persona_descriptions`, the two keys SillyTavern's persona
/// editor writes. Only the keys taverne knows are written, so a key
/// SillyTavern keeps there, such as `connections`, stays as it was.
///
/// The persona's picture is not written: the settings hold the name of a file
/// in the `User Avatars` folder ([`Persona::picture`]), and a persona whose
/// file is missing shows SillyTavern's default picture.
pub fn save(settings: &mut Settings, persona: &Persona) {
    let avatar = persona.avatar.as_str();
    settings.set(
        &[POWER_USER, NAMES, avatar],
        Value::from(persona.name.as_str()),
    );
    let described = [
        ("description", Value::from(persona.description.as_str())),
        ("position", Value::from(persona.position.number())),
        ("depth", Value::from(persona.depth)),
        ("role", Value::from(persona.role.number())),
        ("lorebook", Value::from(persona.lorebook.as_str())),
        ("title", Value::from(persona.title.as_str())),
    ];
    for (key, value) in described {
        settings.set(&[POWER_USER, DESCRIPTIONS, avatar, key], value);
    }
}

/// Takes the persona `avatar` out of the settings, name and description both,
/// and clears `default_persona` when it named that persona. Answers the
/// persona that was there, or `None` when the settings list none, and then
/// writes nothing.
///
/// `user_avatar` is left alone: SillyTavern picks another selected persona
/// when it loads, and until then [`active`] answers `None`.
pub fn remove(settings: &mut Settings, avatar: &str) -> Option<Persona> {
    let found = by_avatar(settings, avatar)?;
    let was_default = default(settings).is_some_and(|had| had.avatar == found.avatar);
    settings.remove(&[POWER_USER, NAMES, avatar]);
    settings.remove(&[POWER_USER, DESCRIPTIONS, avatar]);
    if was_default {
        clear_default(settings);
    }
    Some(found)
}

/// Makes the persona whose picture file is `avatar` the one SillyTavern writes
/// a new chat with, `default_persona`, and answers it. Answers `None` and
/// writes nothing when the settings list no such persona.
pub fn set_default(settings: &mut Settings, avatar: &str) -> Option<Persona> {
    let found = by_avatar(settings, avatar)?;
    settings.set(&[POWER_USER, DEFAULT], Value::from(found.avatar.as_str()));
    Some(found)
}

/// Leaves a new chat without a persona of its own to start from, so that it
/// takes the selected one. The key stays where the file had it, holding null.
pub fn clear_default(settings: &mut Settings) {
    settings.set(&[POWER_USER, DEFAULT], Value::Null);
}

/// The persona whose picture file is `avatar`, or `None` when the settings
/// list none.
pub fn by_avatar(settings: &Settings, avatar: &str) -> Option<Persona> {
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

/// What the persona is bound to, `persona_descriptions[<avatar>].connections`
/// of SillyTavern's `public/scripts/personas.js`: one
/// `{"type": "character", "id": "<avatar>.png"}` or
/// `{"type": "group", "id": "<group id>"}` per binding
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/personas.js#L1735>).
///
/// Taverne does not read a binding for the prompt, so [`Persona`] does not
/// carry it; these two reach it where it lies, and [`save`] leaves it alone.
pub fn connections(settings: &Settings, avatar: &str) -> Vec<Value> {
    settings
        .at(&[POWER_USER, DESCRIPTIONS, avatar, "connections"])
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

/// Writes what the persona `avatar` is bound to, over whatever was there.
pub fn set_connections(settings: &mut Settings, avatar: &str, connections: Vec<Value>) {
    settings.set(
        &[POWER_USER, DESCRIPTIONS, avatar, "connections"],
        Value::Array(connections),
    );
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
