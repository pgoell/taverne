//! The commands over the world info, as SillyTavern's
//! `registerWorldInfoSlashCommands` of `public/scripts/world-info.js`
//! registers them
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/world-info.js>).
//!
//! An entry is read and written as the file's own JSON rather than as a
//! [`crate::prompt::world_info::book::Book`], so that every key the file
//! carries survives a write. [`fields`] is what says how a field is read.

mod books;
mod entries;
mod fields;
mod timers;

use serde_json::{Map, Value, json};

pub use books::COMMANDS as BOOKS;
pub use entries::COMMANDS as ENTRIES;
pub use timers::COMMANDS as TIMERS;

use super::site;
use crate::extensions::script::commands::Call;
use crate::extensions::script::run::error::Error;
use crate::store::worlds::Worlds;

/// The most entries one book holds, `MAX_UID` of `getFreeWorldEntryUid`.
const MOST_ENTRIES: i64 = 1_000_000;

/// The lorebook `name` as the file holds it, or `None` when the folder holds
/// no book of that name, which is what `getEntriesFromFile` warns about.
fn book(call: &Call<'_, '_>, name: &str) -> Result<Option<Value>, Error> {
    let data = call.run.state().data().clone();
    let known = Worlds::new(&data).names().map_err(site::refused)?;
    if !known.iter().any(|held| held == name) {
        return Ok(None);
    }
    let stored = Worlds::new(&data).stored(name).map_err(site::refused)?;
    Ok(stored.get("entries").is_some().then_some(stored))
}

/// Writes the lorebook back through the worlds store, which writes the bytes
/// SillyTavern's own save writes and puts the book on the change feed.
fn save(call: &Call<'_, '_>, name: &str, stored: &Value) -> Result<(), Error> {
    let data = call.run.state().data().clone();
    Worlds::new(&data).save(name, stored).map_err(site::refused)
}

/// Makes the lorebook `name` with no entries in it, as
/// `createNewWorldInfo` does.
fn create(call: &Call<'_, '_>, name: &str) -> Result<(), Error> {
    save(call, name, &json!({"entries": {}}))
}

/// A name no book has yet: `wanted` itself, else `wanted (2)`, `wanted (3)`
/// and so on, which is what `getUniqueName` appends.
fn free_name(call: &Call<'_, '_>, wanted: &str) -> Result<String, Error> {
    let data = call.run.state().data().clone();
    let known = Worlds::new(&data).names().map_err(site::refused)?;
    if !known.iter().any(|held| held == wanted) {
        return Ok(wanted.to_owned());
    }
    let mut turn = 2;
    loop {
        let tried = format!("{wanted} ({turn})");
        if !known.iter().any(|held| held == &tried) {
            return Ok(tried);
        }
        turn += 1;
    }
}

/// The name a book made for a chat, a character or a persona takes when the
/// call named none: SillyTavern's own fallback, with every character but a
/// letter, a digit, a space and a hyphen turned into an underscore, runs of
/// underscores squeezed to one, and cut to 64 characters.
fn fallback_name(about: &str) -> String {
    let safe: String = about
        .chars()
        .map(|char| {
            if char.is_ascii_alphanumeric() || char == ' ' || char == '-' {
                char
            } else {
                '_'
            }
        })
        .collect();
    let mut squeezed = String::new();
    for char in safe.chars() {
        if char == '_' && squeezed.ends_with('_') {
            continue;
        }
        squeezed.push(char);
    }
    squeezed.chars().take(64).collect()
}

/// The entries of a book, keyed by their uid as the file keys them.
fn held(stored: &Value) -> Map<String, Value> {
    stored
        .get("entries")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

/// The entry of `uid`, found by the uid it carries as `getEntryFieldCallback`
/// finds it, which is what lets a file whose key and `uid` disagree still be
/// read.
fn entry<'a>(stored: &'a Value, uid: &str) -> Option<&'a Value> {
    let entries = stored.get("entries")?.as_object()?;
    entries
        .get(uid)
        .or_else(|| entries.values().find(|entry| wrote_uid(entry) == uid))
}

/// The key the book holds the entry of `uid` under.
fn key_of(stored: &Value, uid: &str) -> Option<String> {
    let entries = stored.get("entries")?.as_object()?;
    if entries.contains_key(uid) {
        return Some(uid.to_owned());
    }
    entries
        .iter()
        .find(|(_, entry)| wrote_uid(entry) == uid)
        .map(|(key, _)| key.clone())
}

/// The `uid` an entry carries, as text.
fn wrote_uid(entry: &Value) -> String {
    entry
        .get("uid")
        .map(crate::extensions::script::run::value::from_json)
        .unwrap_or_default()
}

/// The smallest uid the book does not hold, `getFreeWorldEntryUid`.
fn free_uid(stored: &Value) -> Option<i64> {
    let entries = held(stored);
    (0..MOST_ENTRIES).find(|uid| !entries.contains_key(&uid.to_string()))
}
