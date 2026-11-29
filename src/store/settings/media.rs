use serde_json::Value;

use crate::store::settings::file::Settings;

/// The global switch, `power_user.forbid_external_media`.
const FORBID: [&str; 2] = ["power_user", "forbid_external_media"];

/// The entities that allow external media whatever the switch says.
const ALLOWED: [&str; 2] = ["power_user", "external_media_allowed_overrides"];

/// The entities that keep external media out whatever the switch says.
const FORBIDDEN: [&str; 2] = ["power_user", "external_media_forbidden_overrides"];

/// What one entity settles for itself, over the global switch. SillyTavern's
/// `isExternalMediaAllowed` of `public/scripts/chats.js` reads it from the two
/// override lists, the allowed one first
/// (<https://github.com/SillyTavern/SillyTavern/blob/release/public/scripts/chats.js>).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Choice {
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
pub struct Policy {
    /// Whether external media is kept out of every chat that does not allow it
    /// for itself.
    pub forbid: bool,
    /// The entities the allowed list names, in the order it holds them.
    pub allowed: Vec<String>,
    /// The entities the forbidden list names, in the order it holds them.
    pub forbidden: Vec<String>,
}

impl Policy {
    /// What `entity` settles for itself.
    pub fn choice(&self, entity: &str) -> Choice {
        let names = |list: &[String]| list.iter().any(|named| named == entity);
        match (names(&self.allowed), names(&self.forbidden)) {
            (true, _) => Choice::Allowed,
            (false, true) => Choice::Forbidden,
            (false, false) => Choice::Global,
        }
    }
}

/// The policy `settings.json` holds. SillyTavern's `public/scripts/power-user.js`
/// defaults `forbid_external_media` to `true` and both override lists to empty,
/// so a file that holds none of those keys, or holds something of another type,
/// keeps external media out
/// (<https://github.com/SillyTavern/SillyTavern/blob/release/public/scripts/power-user.js>).
pub fn policy(settings: &Settings) -> Policy {
    Policy {
        forbid: settings
            .at(&FORBID)
            .and_then(Value::as_bool)
            .unwrap_or(true),
        allowed: list(settings, &ALLOWED),
        forbidden: list(settings, &FORBIDDEN),
    }
}

/// Throws the global switch, keeping every other key and the order the keys
/// are in.
pub fn set_forbid(settings: &mut Settings, forbid: bool) {
    settings.set(&FORBID, Value::Bool(forbid));
}

/// Puts `entity` in the list `choice` names and out of the other one, so that
/// no entity is in both, as SillyTavern's own three radio buttons leave them.
/// Every other entity keeps its place.
pub fn set_choice(settings: &mut Settings, entity: &str, choice: Choice) {
    put(settings, &ALLOWED, entity, choice == Choice::Allowed);
    put(settings, &FORBIDDEN, entity, choice == Choice::Forbidden);
}

fn put(settings: &mut Settings, at: &[&str; 2], entity: &str, named: bool) {
    let mut entities = list(settings, at);
    entities.retain(|held| held != entity);
    if named {
        entities.push(entity.to_owned());
    }
    settings.set(at, Value::from(entities));
}

fn list(settings: &Settings, at: &[&str; 2]) -> Vec<String> {
    settings
        .at(at)
        .and_then(Value::as_array)
        .map(|held| {
            held.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}
