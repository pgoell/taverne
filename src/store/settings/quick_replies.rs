use serde_json::{Map, Value};

use crate::store::settings::file::Settings;

/// Where the quick reply extension keeps its settings, as `QuickReplySettings`
/// writes them
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/quick-reply/src/QuickReplySettings.js#L74>).
const SETTINGS: [&str; 2] = ["extension_settings", "quickReplyV2"];

/// The set list every chat shows, `quickReplyV2.config`.
const CONFIG: &str = "config";

/// The set lists of single characters, each under the character's avatar,
/// `quickReplyV2.characterConfigs`.
const CHARACTERS: &str = "characterConfigs";

/// The key a chat's own set list lives under in its `chat_metadata`, which
/// `QuickReplySettings.save` writes
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/quick-reply/src/QuickReplySettings.js#L78>).
pub const CHAT_METADATA: &str = "quickReply";

const SET_LIST: &str = "setList";

/// One set in a set list: which set, and whether its buttons are shown. The
/// shape of `QuickReplySetLink`
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/quick-reply/src/QuickReplySetLink.js#L115>).
///
/// SillyTavern holds the set itself here and writes its name, and drops an
/// entry whose set it cannot find when it reads the list. taverne keeps the
/// name it read, whether or not a set has it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SetLink {
    /// The name of the set.
    pub set: String,
    pub is_visible: bool,
    kept: Map<String, Value>,
}

impl SetLink {
    /// The entry for the set `set`, whose buttons are drawn when `is_visible`.
    pub fn new(set: impl Into<String>, is_visible: bool) -> Self {
        Self {
            set: set.into(),
            is_visible,
            kept: Map::new(),
        }
    }

    fn from_fields(fields: &Map<String, Value>) -> Self {
        Self {
            set: fields
                .get("set")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            is_visible: fields
                .get("isVisible")
                .and_then(Value::as_bool)
                .unwrap_or(true),
            kept: fields.clone(),
        }
    }

    fn to_fields(&self) -> Map<String, Value> {
        let mut fields = self.kept.clone();
        fields.insert("set".to_owned(), self.set.clone().into());
        fields.insert("isVisible".to_owned(), self.is_visible.into());
        fields
    }
}

/// Which sets are shown, and in what order. The shape of `QuickReplyConfig`,
/// which the global settings, a character and a chat each hold one of
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/quick-reply/src/QuickReplyConfig.js#L115>).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Config {
    pub set_list: Vec<SetLink>,
    kept: Map<String, Value>,
}

impl Config {
    /// The config `found` holds, empty for anything that is no JSON object, as
    /// `QuickReplyConfig.from` reads a missing `setList` as an empty one.
    pub fn from_value(found: Option<&Value>) -> Self {
        let Some(Value::Object(fields)) = found else {
            return Self::default();
        };
        Self {
            set_list: fields
                .get(SET_LIST)
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or_default()
                .iter()
                .filter_map(Value::as_object)
                .map(SetLink::from_fields)
                .collect(),
            kept: fields.clone(),
        }
    }

    /// The config as `QuickReplyConfig.toJSON` writes it, over the keys the
    /// settings carried. SillyTavern writes `setList` alone, so a key it does
    /// not know is lost the next time it saves; taverne keeps it.
    pub fn to_value(&self) -> Value {
        let mut fields = self.kept.clone();
        fields.insert(
            SET_LIST.to_owned(),
            Value::Array(
                self.set_list
                    .iter()
                    .map(|link| Value::Object(link.to_fields()))
                    .collect(),
            ),
        );
        Value::Object(fields)
    }

    /// Whether the config shows no set at all, which is what
    /// `QuickReplySettings.toJSON` drops a character's config for.
    pub fn is_empty(&self) -> bool {
        self.set_list.is_empty()
    }
}

/// The switches of the quick reply bar, which sit beside the set lists in
/// `quickReplyV2`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Switches {
    /// Whether the quick reply bar is shown at all.
    pub is_enabled: bool,
    /// Whether every set's buttons share one row rather than a row each.
    pub is_combined: bool,
    /// Whether the bar stands in a window of its own.
    pub is_popout: bool,
    /// Whether the button that opens that window is shown.
    pub show_popout_button: bool,
}

impl Default for Switches {
    /// What a `new QuickReplySettings()` holds: the bar off, and the button
    /// that pops it out shown.
    fn default() -> Self {
        Self {
            is_enabled: false,
            is_combined: false,
            is_popout: false,
            show_popout_button: true,
        }
    }
}

/// The switches the settings hold, each at the default for a key the settings
/// lack.
pub fn switches(settings: &Settings) -> Switches {
    let fresh = Switches::default();
    let flag = |key: &str, missing: bool| {
        settings
            .at(&[SETTINGS[0], SETTINGS[1], key])
            .and_then(Value::as_bool)
            .unwrap_or(missing)
    };
    Switches {
        is_enabled: flag("isEnabled", fresh.is_enabled),
        is_combined: flag("isCombined", fresh.is_combined),
        is_popout: flag("isPopout", fresh.is_popout),
        show_popout_button: flag("showPopoutButton", fresh.show_popout_button),
    }
}

/// Writes the switches, keeping every other key and the order the keys are in.
pub fn set_switches(settings: &mut Settings, want: Switches) {
    for (key, value) in [
        ("isEnabled", want.is_enabled),
        ("isCombined", want.is_combined),
        ("isPopout", want.is_popout),
        ("showPopoutButton", want.show_popout_button),
    ] {
        settings.set(&[SETTINGS[0], SETTINGS[1], key], Value::Bool(value));
    }
}

/// The set list every chat shows.
pub fn config(settings: &Settings) -> Config {
    Config::from_value(settings.at(&[SETTINGS[0], SETTINGS[1], CONFIG]))
}

/// Writes the set list every chat shows, keeping every other key.
pub fn set_config(settings: &mut Settings, config: &Config) {
    settings.set(&[SETTINGS[0], SETTINGS[1], CONFIG], config.to_value());
}

/// The set list of the character whose card file is `avatar`, empty when it
/// has none.
pub fn character_config(settings: &Settings, avatar: &str) -> Config {
    Config::from_value(settings.at(&[SETTINGS[0], SETTINGS[1], CHARACTERS, avatar]))
}

/// Writes the set list of the character whose card file is `avatar`.
///
/// A config that shows no set is taken out instead, which is what
/// `QuickReplySettings.toJSON` does with it, so the settings do not fill up
/// with an entry per character the user once opened.
pub fn set_character_config(settings: &mut Settings, avatar: &str, config: &Config) {
    let path = [SETTINGS[0], SETTINGS[1], CHARACTERS, avatar];
    if config.is_empty() {
        settings.remove(&path);
        return;
    }
    settings.set(&path, config.to_value());
}
