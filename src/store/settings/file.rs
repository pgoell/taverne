use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use serde::Serialize;
use serde_json::ser::{PrettyFormatter, Serializer};
use serde_json::{Map, Value};

use crate::extensions::script::parse::Flags;
use crate::prompt::macros::context::Rules;
use crate::store::data_dir::{DataDir, DataDirError};
use crate::store::settings::secrets::SecretsCipherError;

/// SillyTavern writes the file as `JSON.stringify(settings, null, 4)` in
/// `writeSettings` of `src/endpoints/settings.js`
/// (<https://github.com/SillyTavern/SillyTavern/blob/release/src/endpoints/settings.js>),
/// which indents with four spaces and ends in no newline.
const INDENT: &[u8] = b"    ";

const PRESET: [&str; 2] = ["oai_settings", "preset_settings_openai"];

/// Where SillyTavern's variables extension keeps the variables that every chat
/// shares, as `public/scripts/variables.js` reads them.
const VARIABLES: [&str; 3] = ["extension_settings", "variables", "global"];

/// The switch between SillyTavern's two macro engines, which `public/index.html`
/// offers as "Experimental new Macro Engine".
const MACRO_ENGINE: [&str; 2] = ["power_user", "experimental_macro_engine"];

/// Where SillyTavern keeps the parser flags a script starts with, keyed by the
/// numbers of its own `PARSER_FLAG` enum: 1 is `STRICT_ESCAPING` and 2 is
/// `REPLACE_GETVAR`.
const PARSER_FLAGS: [&str; 4] = ["power_user", "stscript", "parser", "flags"];

/// The global switch over media from another origin.
const FORBID_MEDIA: [&str; 2] = ["power_user", "forbid_external_media"];

/// The entities that allow external media whatever the switch says.
const MEDIA_ALLOWED: [&str; 2] = ["power_user", "external_media_allowed_overrides"];

/// The entities that keep external media out whatever the switch says.
const MEDIA_FORBIDDEN: [&str; 2] = ["power_user", "external_media_forbidden_overrides"];

/// What one entity settles about external media for itself, over the global
/// switch. SillyTavern's `isExternalMediaAllowed` of `public/scripts/chats.js`
/// reads it from the two override lists, the allowed one first
/// (<https://github.com/SillyTavern/SillyTavern/blob/release/public/scripts/chats.js>).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MediaChoice {
    /// Neither list names it, so the switch decides.
    #[default]
    Global,
    /// The allowed list names it.
    Allowed,
    /// The forbidden list names it.
    Forbidden,
}

/// Whether messages may load pictures, sound and video from another origin,
/// as `settings.json` holds it.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ExternalMedia {
    /// Whether external media is kept out of every chat that does not allow it
    /// for itself.
    pub forbid: bool,
    /// The entities the allowed list names, in the order it holds them.
    pub allowed: Vec<String>,
    /// The entities the forbidden list names, in the order it holds them.
    pub forbidden: Vec<String>,
}

impl ExternalMedia {
    /// What `entity` settles for itself.
    pub fn choice(&self, entity: &str) -> MediaChoice {
        let names = |list: &[String]| list.iter().any(|named| named == entity);
        match (names(&self.allowed), names(&self.forbidden)) {
            (true, _) => MediaChoice::Allowed,
            (false, true) => MediaChoice::Forbidden,
            (false, false) => MediaChoice::Global,
        }
    }
}

/// The lock that [`Settings::change`] takes for the file at `path`.
fn lock(path: &Path) -> Arc<Mutex<()>> {
    static LOCKS: LazyLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> = LazyLock::new(Mutex::default);
    let mut locks = LOCKS.lock().unwrap_or_else(PoisonError::into_inner);
    Arc::clone(locks.entry(path.to_owned()).or_default())
}

/// Why the settings could not be read or written.
#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("the file holds no JSON object")]
    NotAnObject,
    #[error("the file is no JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Dir(#[from] DataDirError),
    #[error(transparent)]
    Cipher(#[from] SecretsCipherError),
}

/// SillyTavern's `settings.json`, as the keys it holds. taverne knows a few of
/// the hundreds of keys in it; every other key keeps its value and its place,
/// so that SillyTavern reads the file taverne wrote as its own:
///
/// ```
/// use taverne::store::settings::file::Settings;
///
/// let stored = "{\n    \"user_avatar\": \"ada.png\",\n    \"themes\": [\n        1\n    ]\n}";
/// let mut settings = Settings::parse(stored).expect("the settings parse");
/// settings.set(&["user_avatar"], "zoe.png".into());
/// assert_eq!(settings.render(), stored.replace("ada.png", "zoe.png"));
/// ```
#[derive(Clone, Debug)]
pub struct Settings {
    keys: Map<String, Value>,
}

impl Settings {
    /// Reads the text of a `settings.json`.
    pub fn parse(text: &str) -> Result<Self, SettingsError> {
        Self::from_value(serde_json::from_str(text)?)
    }

    pub(crate) fn from_value(value: Value) -> Result<Self, SettingsError> {
        match value {
            Value::Object(keys) => Ok(Self { keys }),
            _ => Err(SettingsError::NotAnObject),
        }
    }

    /// Reads the `settings.json` of the data folder.
    pub fn read(data: &DataDir) -> Result<Self, SettingsError> {
        let path = data.settings();
        let text =
            fs::read_to_string(&path).map_err(|source| SettingsError::Io { path, source })?;
        Self::parse(&text)
    }

    /// Reads the `settings.json` of the data folder, or starts empty settings
    /// when the folder has none yet, as on the first run.
    pub fn read_or_new(data: &DataDir) -> Result<Self, SettingsError> {
        match Self::read(data) {
            Err(SettingsError::Io { source, .. }) if source.kind() == io::ErrorKind::NotFound => {
                Ok(Self { keys: Map::new() })
            }
            read => read,
        }
    }

    /// The settings as SillyTavern writes them.
    pub fn render(&self) -> String {
        let mut text = Vec::new();
        let mut writer =
            Serializer::with_formatter(&mut text, PrettyFormatter::with_indent(INDENT));
        self.keys
            .serialize(&mut writer)
            .expect("the keys write to a vector");
        String::from_utf8(text).expect("serde_json writes UTF-8")
    }

    /// Writes the settings over the `settings.json` of the data folder, as
    /// SillyTavern writes it.
    pub fn save(&self, data: &DataDir) -> Result<(), SettingsError> {
        let text = self.render();
        data.write(&data.settings(), &mut text.as_bytes())?;
        Ok(())
    }

    /// Reads the `settings.json` of the data folder, empty settings when it has
    /// none yet, hands it to `change`, and
    /// writes it back when `change` left it different. One change at a time
    /// runs on each data folder, so two that overlap cannot lose either's
    /// keys; a write made by SillyTavern in between still can.
    pub fn change<T, E: From<SettingsError>>(
        data: &DataDir,
        change: impl FnOnce(&mut Self) -> Result<T, E>,
    ) -> Result<T, E> {
        let lock = lock(&data.settings());
        let _held = lock.lock().unwrap_or_else(PoisonError::into_inner);
        let mut settings = Self::read_or_new(data)?;
        let before = settings.render();
        let answer = change(&mut settings)?;
        if settings.render() != before {
            settings.save(data)?;
        }
        Ok(answer)
    }

    /// The value `path` names, a key per step, or `None` when a step names
    /// nothing or holds no object.
    pub fn at(&self, path: &[&str]) -> Option<&Value> {
        let (first, rest) = path.split_first()?;
        let mut found = self.keys.get(*first)?;
        for step in rest {
            found = found.get(*step)?;
        }
        Some(found)
    }

    /// Puts `value` where `path` names, keeping every other key and the order
    /// the keys are in. A key `path` crosses that holds no object comes to hold
    /// one.
    pub fn set(&mut self, path: &[&str], value: Value) {
        put(&mut self.keys, path, value);
    }

    /// Puts the fields of `changed` into the object `path` names, keeping
    /// every key it does not name and the order the keys are in, which is how
    /// an extension's settings route writes the keys it was sent. A field
    /// whose new value and held value are both objects is merged a key
    /// deeper, so a change under one provider's own key leaves the other keys
    /// under it alone; anything else takes the held value's place whole.
    ///
    /// ```
    /// use serde_json::{Map, Value, json};
    /// use taverne::store::settings::file::Settings;
    ///
    /// let mut settings = Settings::parse(
    ///     r#"{"extension_settings": {"tts": {"enabled": false, "System": {"rate": 1.0, "pitch": 1.0}}}}"#,
    /// )
    /// .expect("the settings parse");
    /// let changed = json!({"enabled": true, "System": {"rate": 1.4}});
    /// let Value::Object(changed) = changed else { unreachable!() };
    ///
    /// settings.merge_at(&["extension_settings", "tts"], changed);
    ///
    /// assert_eq!(settings.at(&["extension_settings", "tts", "enabled"]), Some(&json!(true)));
    /// assert_eq!(settings.at(&["extension_settings", "tts", "System", "rate"]), Some(&json!(1.4)));
    /// assert_eq!(settings.at(&["extension_settings", "tts", "System", "pitch"]), Some(&json!(1.0)));
    /// ```
    pub fn merge_at(&mut self, path: &[&str], changed: Map<String, Value>) {
        let mut held = self
            .at(path)
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        for (key, value) in changed {
            match (held.get_mut(&key), value) {
                (Some(Value::Object(inner)), Value::Object(value)) => inner.extend(value),
                (_, value) => {
                    held.insert(key, value);
                }
            }
        }
        self.set(path, Value::Object(held));
    }

    /// Takes the key `path` names out and answers what was there, or `None`
    /// when a step names nothing or holds no object. Every key that is left
    /// keeps its value and its place.
    pub fn remove(&mut self, path: &[&str]) -> Option<Value> {
        let (last, above) = path.split_last()?;
        let mut keys = &mut self.keys;
        for step in above {
            keys = keys.get_mut(*step)?.as_object_mut()?;
        }
        keys.shift_remove(*last)
    }

    /// The name of the active chat completion preset.
    pub fn preset(&self) -> Option<&str> {
        self.at(&PRESET)?.as_str()
    }

    /// Makes the preset `name` the active chat completion preset.
    pub fn set_preset(&mut self, name: &str) {
        self.set(&PRESET, Value::from(name));
    }

    /// The variables every chat shares, which the `{{setglobalvar}}` family of
    /// macros reads and writes.
    pub fn variables(&self) -> Option<&Map<String, Value>> {
        self.at(&VARIABLES)?.as_object()
    }

    /// Puts the shared variables back, keeping every other key and the order
    /// the keys are in.
    pub fn set_variables(&mut self, variables: &Map<String, Value>) {
        self.set(&VARIABLES, Value::Object(variables.clone()));
    }

    /// Which engine's rules resolve a prompt's macros. The key is off for the
    /// engine SillyTavern had before 1.19.0; a file that carries no such key,
    /// or carries something that is no boolean, gets the current engine, which
    /// is what `public/scripts/power-user.js` defaults it to.
    pub fn macro_rules(&self) -> Rules {
        match self.at(&MACRO_ENGINE).and_then(Value::as_bool) {
            Some(false) => Rules::Legacy,
            _ => Rules::Current,
        }
    }

    /// The parser flags a script starts with. A file that carries none, which
    /// is what a fresh installation writes, starts every flag off.
    pub fn parser_flags(&self) -> Flags {
        let held = self.at(&PARSER_FLAGS).and_then(Value::as_object);
        let on = |flag: &str| {
            held.and_then(|held| held.get(flag))
                .and_then(Value::as_bool)
                .unwrap_or(false)
        };
        Flags {
            strict_escaping: on("1"),
            replace_getvar: on("2"),
        }
    }

    /// Switches the engine, keeping every other key and the order the keys are
    /// in.
    pub fn set_macro_rules(&mut self, rules: Rules) {
        self.set(&MACRO_ENGINE, Value::Bool(rules == Rules::Current));
    }

    /// What the file says about media from another origin. SillyTavern's
    /// `public/scripts/power-user.js` defaults `forbid_external_media` to
    /// `true` and both override lists to empty, so a file that holds none of
    /// those keys, or holds something of another type, keeps external media out
    /// (<https://github.com/SillyTavern/SillyTavern/blob/release/public/scripts/power-user.js>).
    pub fn external_media(&self) -> ExternalMedia {
        ExternalMedia {
            forbid: self
                .at(&FORBID_MEDIA)
                .and_then(Value::as_bool)
                .unwrap_or(true),
            allowed: self.entities(&MEDIA_ALLOWED),
            forbidden: self.entities(&MEDIA_FORBIDDEN),
        }
    }

    /// Throws the global switch over external media, keeping every other key
    /// and the order the keys are in.
    pub fn set_forbid_external_media(&mut self, forbid: bool) {
        self.set(&FORBID_MEDIA, Value::Bool(forbid));
    }

    /// Puts `entity` in the override list `choice` names and out of the other
    /// one, so that no entity is in both, as SillyTavern's own three radio
    /// buttons leave them. Every other entity keeps its place.
    pub fn set_external_media(&mut self, entity: &str, choice: MediaChoice) {
        self.name_entity(&MEDIA_ALLOWED, entity, choice == MediaChoice::Allowed);
        self.name_entity(&MEDIA_FORBIDDEN, entity, choice == MediaChoice::Forbidden);
    }

    fn name_entity(&mut self, at: &[&str; 2], entity: &str, named: bool) {
        let mut entities = self.entities(at);
        entities.retain(|held| held != entity);
        if named {
            entities.push(entity.to_owned());
        }
        self.set(at, Value::from(entities));
    }

    fn entities(&self, at: &[&str; 2]) -> Vec<String> {
        self.at(at)
            .and_then(Value::as_array)
            .map(|held| {
                held.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default()
    }
}

fn put(keys: &mut Map<String, Value>, path: &[&str], value: Value) {
    match path {
        [] => {}
        [last] => {
            keys.insert((*last).to_owned(), value);
        }
        [step, rest @ ..] => {
            let found = keys
                .entry(*step)
                .or_insert_with(|| Value::Object(Map::new()));
            if !found.is_object() {
                *found = Value::Object(Map::new());
            }
            if let Value::Object(below) = found {
                put(below, rest, value);
            }
        }
    }
}
