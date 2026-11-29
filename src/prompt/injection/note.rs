//! The author's note: the settings a chat keeps for it, the defaults the user
//! keeps for every chat, and the note a character carries.
//!
//! Follows `public/scripts/extensions/authors-note.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/release/public/scripts/extensions/authors-note.js>):
//! `metadata_keys` and `loadSettings` read it, and `setFloatingPrompt` decides
//! whether this turn is one it goes in on.

use serde_json::{Map, Value};

use crate::prompt::injection::prompts::Place;
use crate::store::settings::file::Settings;
use crate::store::settings::personas::Role;

const PROMPT: &str = "note_prompt";
const INTERVAL: &str = "note_interval";
const POSITION: &str = "note_position";
const DEPTH: &str = "note_depth";
const ROLE: &str = "note_role";

/// Where `extension_settings` keeps the note's defaults and the per-character
/// notes.
const SETTINGS: [&str; 2] = ["extension_settings", "note"];

const CHARA: &str = "chara";

/// `loadSettings`' `DEFAULT_DEPTH`, for a chat and a user who name none.
const DEFAULT_DEPTH: i64 = 4;
/// `loadSettings`' `DEFAULT_POSITION`, which is `extension_prompt_types.IN_CHAT`.
const DEFAULT_POSITION: i64 = 1;
/// `loadSettings`' `DEFAULT_INTERVAL`: every message.
const DEFAULT_INTERVAL: i64 = 1;

/// The author's note of one chat.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Note {
    /// `note_prompt`, the text itself, with its macros still unresolved.
    pub text: String,
    /// `note_interval`: the note goes in every this many messages the persona
    /// sends. Zero or less turns it off, and one puts it in every turn,
    /// including the first of a chat nobody has written in yet.
    pub interval: i64,
    /// `note_position`.
    pub place: Place,
    /// `note_depth`: how many messages from the end it goes in at, for
    /// [`Place::InChat`].
    pub depth: i64,
    /// `note_role`: whose turn it goes in as, for [`Place::InChat`].
    pub role: Role,
}

impl Note {
    /// Reads the note of a chat whose `chat_metadata` is `metadata`, as
    /// `loadSettings` reads it: the chat's own key, else the default in
    /// `extension_settings.note`, else SillyTavern's own default.
    ///
    /// `metadata` is what [`crate::format::chat::Header::metadata`] answers, so a chat
    /// with no header reads the defaults alone.
    pub fn read(metadata: Option<&Map<String, Value>>, settings: &Settings) -> Self {
        let stored = |key: &str| metadata.and_then(|fields| fields.get(key));
        let default = |key: &str| settings.at(&[SETTINGS[0], SETTINGS[1], key]);
        let text = |stored: Option<&Value>, key: &str| {
            as_text(stored)
                .or_else(|| as_text(default(key)))
                .unwrap_or_default()
        };
        let number = |stored: Option<&Value>, key: &str| {
            as_number(stored).or_else(|| as_number(default(key)))
        };
        Self {
            text: text(stored(PROMPT), "default"),
            interval: number(stored(INTERVAL), "defaultInterval").unwrap_or(DEFAULT_INTERVAL),
            place: Place::of(
                number(stored(POSITION), "defaultPosition").unwrap_or(DEFAULT_POSITION),
            ),
            depth: number(stored(DEPTH), "defaultDepth").unwrap_or(DEFAULT_DEPTH),
            role: number(stored(ROLE), "defaultRole").map_or(Role::System, Role::of),
        }
    }

    /// Writes the note into a chat's `chat_metadata` under SillyTavern's five
    /// keys, leaving every other key where it is and as it was.
    pub fn write(&self, metadata: &mut Map<String, Value>) {
        for (key, value) in [
            (PROMPT, Value::from(self.text.as_str())),
            (INTERVAL, Value::from(self.interval)),
            (POSITION, Value::from(self.place.number())),
            (DEPTH, Value::from(self.depth)),
            (ROLE, Value::from(self.role.number())),
        ] {
            metadata.insert(key.to_owned(), value);
        }
    }

    /// Whether the note goes in on this turn. `user_messages` is how many of
    /// the chat's messages the persona sent, which is what `setFloatingPrompt`
    /// counts.
    ///
    /// An interval of one counts as one message however short the chat is, so
    /// that note goes in from the first turn; any other interval needs a
    /// message the persona sent, and then a count the interval divides.
    pub fn fires(&self, user_messages: usize) -> bool {
        let counted = if self.interval == 1 {
            1
        } else {
            i64::try_from(user_messages).unwrap_or(i64::MAX)
        };
        if counted <= 0 || self.interval <= 0 {
            return false;
        }
        if counted >= self.interval {
            return counted % self.interval == 0;
        }
        false
    }
}

/// Where a character's own note goes against the chat's note,
/// `chara_note_position` of `authors-note.js`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CharaPlace {
    /// `replace`: the character's note stands in for the chat's.
    #[default]
    Replace,
    /// `before`: above the chat's note.
    Before,
    /// `after`: below the chat's note.
    After,
}

impl CharaPlace {
    /// Reads the number the settings hold. `setFloatingPrompt` falls through
    /// to replacing for any number it knows no place for.
    pub fn of(number: i64) -> Self {
        match number {
            1 => Self::Before,
            2 => Self::After,
            _ => Self::Replace,
        }
    }

    /// The number this place is stored as.
    pub fn number(self) -> i64 {
        match self {
            Self::Replace => 0,
            Self::Before => 1,
            Self::After => 2,
        }
    }
}

/// The note one character carries, an entry of `extension_settings.note.chara`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CharaNote {
    /// `prompt`, with its macros still unresolved.
    pub text: String,
    /// `useChara`: whether the box beside the note is checked. Unchecked, the
    /// note is kept but left out of the prompt.
    pub used: bool,
    pub place: CharaPlace,
}

impl CharaNote {
    /// The note the settings keep for the character whose picture file is
    /// `card` without its extension, which is the name `getCharaFilename` of
    /// `public/scripts/utils.js` gives and the name the entries are keyed by.
    /// `None` when the settings keep none.
    pub fn read(settings: &Settings, card: &str) -> Option<Self> {
        let entries = settings
            .at(&[SETTINGS[0], SETTINGS[1], CHARA])?
            .as_array()?;
        let found = entries
            .iter()
            .find(|entry| as_text(entry.get("name")).as_deref() == Some(card))?;
        Some(Self {
            text: as_text(found.get("prompt")).unwrap_or_default(),
            used: found
                .get("useChara")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            place: as_number(found.get("position")).map_or(CharaPlace::Replace, CharaPlace::of),
        })
    }

    /// `note` with this character's note folded in where [`Self::place`] says,
    /// as `setFloatingPrompt` folds it. Answers `note` as it is while the box
    /// beside the character's note is unchecked.
    pub fn apply(&self, note: &str) -> String {
        if !self.used {
            return note.to_owned();
        }
        match self.place {
            CharaPlace::Replace => self.text.clone(),
            CharaPlace::Before => format!("{}\n{note}", self.text),
            CharaPlace::After => format!("{note}\n{}", self.text),
        }
    }
}

fn as_text(value: Option<&Value>) -> Option<String> {
    value.and_then(Value::as_str).map(str::to_owned)
}

fn as_number(value: Option<&Value>) -> Option<i64> {
    value.and_then(Value::as_i64)
}
