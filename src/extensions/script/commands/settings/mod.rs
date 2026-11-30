//! The store and settings commands that are not a character, a group, a
//! persona or a lorebook: the prompt templates, the connection, the regex
//! scripts, reasoning, the tools, and the data bank.
//!
//! Most of these 57 commands read or set one value SillyTavern keeps in
//! `settings.json`, and answer it as text. The shapes they share live here,
//! so that a command is the one line that names its place and the rules that
//! place follows.

mod bank;
mod connection;
mod prompt;
mod reasoning;
mod regex;
mod tools;

use serde_json::Value as Json;

use super::{Call, Command, is_on};
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::Value;
use crate::store::data_dir::{DataDir, Kind};
use crate::store::presets::folder::Folder;
use crate::store::settings::file::{Settings, SettingsError};
use crate::store::settings::profiles::connection as profile;

/// Where SillyTavern keeps the prompt settings.
pub(super) const POWER_USER: &str = "power_user";

/// Every group of the settings commands, which [`super::registry`] adds in
/// one call.
pub const GROUPS: &[&[Command]] = &[
    prompt::TEMPLATES,
    prompt::SWITCHES,
    prompt::ENTRIES,
    connection::CONNECTION,
    connection::PROFILES,
    connection::SECRETS,
    regex::COMMANDS,
    reasoning::COMMANDS,
    tools::COMMANDS,
    bank::ATTACHMENTS,
    bank::VECTORS,
    bank::GALLERY,
];

/// Why a change to the settings stopped: the command's own refusal, or the
/// store's, which [`Settings::change`] reports as a [`SettingsError`] and
/// needs to be able to make of one.
pub(super) struct Refused(Error);

impl From<SettingsError> for Refused {
    fn from(error: SettingsError) -> Self {
        Self(refused(error))
    }
}

/// What a command answers when a store turned it down.
pub(super) fn refused(error: impl std::fmt::Display) -> Error {
    Error::refused(error.to_string())
}

/// The settings of the run's data folder, empty when the folder has none yet.
pub(super) fn settings(call: &Call<'_, '_>) -> Result<Settings, Error> {
    Settings::read_or_new(call.run.state().data()).map_err(refused)
}

/// Hands the settings of the run's data folder to `change` and writes them
/// back when it left them different, so that the change feed carries them.
pub(super) fn change<T>(
    call: &Call<'_, '_>,
    change: impl FnOnce(&mut Settings) -> Result<T, Error>,
) -> Result<T, Error> {
    Settings::change(call.run.state().data(), |settings| {
        change(settings).map_err(Refused)
    })
    .map_err(|Refused(error)| error)
}

/// The text the call was given, or `None` when it was given none or only
/// space, which is how SillyTavern's settings commands tell a read from a
/// write.
pub(super) fn given(call: &Call<'_, '_>) -> Option<String> {
    let text = call.text();
    (!text.trim().is_empty()).then_some(text)
}

/// The boolean the settings keep at `path`, or `default` when they keep none.
pub(super) fn flag_at(settings: &Settings, path: &[&str], default: bool) -> bool {
    settings.at(path).and_then(Json::as_bool).unwrap_or(default)
}

/// The text the settings keep at `path`, empty when they keep none.
pub(super) fn text_at(settings: &Settings, path: &[&str]) -> String {
    settings
        .at(path)
        .and_then(Json::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// Reads or sets the boolean the settings keep at `path`, as SillyTavern's
/// `-state` commands do: with no argument it answers what is there, and with
/// one it sets it to whether that argument reads as on and answers what it
/// now is.
pub(super) fn switch(
    call: &mut Call<'_, '_>,
    path: &[&str],
    default: bool,
) -> Result<Value, Error> {
    let Some(wanted) = given(call) else {
        let held = flag_at(&settings(call)?, path, default);
        return Ok(Value::Text(held.to_string()));
    };
    set_flag(call, path, is_on(&wanted))?;
    Ok(Value::Text(is_on(&wanted).to_string()))
}

/// Turns the boolean at `path` on or off, which is what SillyTavern's `-on`
/// and `-off` commands do. They answer nothing.
pub(super) fn set_flag(call: &mut Call<'_, '_>, path: &[&str], on: bool) -> Result<Value, Error> {
    change(call, |settings| {
        settings.set(path, Json::Bool(on));
        Ok(())
    })?;
    Ok(Value::default())
}

/// Reads or sets the text the settings keep at `path`, as
/// `/start-reply-with` does: with nothing to set it answers what is there,
/// and `force=on` sets the empty text rather than reading.
pub(super) fn text_field(call: &mut Call<'_, '_>, path: &[&str]) -> Result<Value, Error> {
    let wanted = match given(call) {
        Some(wanted) => wanted,
        None if call.named.is_on("force") => String::new(),
        None => return Ok(Value::Text(text_at(&settings(call)?, path))),
    };
    change(call, |settings| {
        settings.set(path, Json::from(wanted.as_str()));
        Ok(())
    })?;
    Ok(Value::Text(wanted))
}

/// Reads or selects the template `power_user.{key}` holds, which is what
/// `/instruct`, `/context`, `/sysprompt` and `/reasoning-template` do.
///
/// Selecting puts the whole template of that name in place, as SillyTavern's
/// template pickers do. `switched` marks a template that carries its own
/// `enabled`: selecting one turns it on, and reading its name while it is off
/// answers nothing unless `forceGet=on` asks anyway.
pub(super) fn template(
    call: &mut Call<'_, '_>,
    kind: Kind,
    key: &str,
    switched: bool,
) -> Result<Value, Error> {
    let held = settings(call)?;
    let on = flag_at(&held, &[POWER_USER, key, "enabled"], false);
    let Some(wanted) = given(call) else {
        if switched && !on && !call.named.is_on("forceGet") {
            return Ok(Value::default());
        }
        return Ok(Value::Text(text_at(&held, &[POWER_USER, key, "name"])));
    };
    let data = call.run.state().data();
    let Some(found) = matched(data, kind, &wanted) else {
        return Ok(Value::default());
    };
    let turn_on = switched.then_some(true);
    change(call, |settings| {
        let mut skipped = Vec::new();
        profile::load(data, settings, kind, &found, key, turn_on, &mut skipped);
        match skipped.first() {
            Some(problem) => Err(Error::refused(problem.clone())),
            None => Ok(()),
        }
    })?;
    Ok(Value::Text(found))
}

/// The preset or template of `kind` that `wanted` names: the one of that
/// name, else one that differs only in case, else the first whose name holds
/// `wanted`.
///
/// SillyTavern searches the names with Fuse.js and takes its best hit
/// (`public/scripts/slash-commands.js`). taverne matches exactly, then
/// without case, then by substring, which finds the same preset for a name a
/// user would type and needs no ranking of its own.
pub(super) fn matched(data: &DataDir, kind: Kind, wanted: &str) -> Option<String> {
    let names = Folder::new(data, kind).names().ok()?;
    let same = names.iter().find(|name| *name == wanted);
    let folded = || names.iter().find(|name| name.eq_ignore_ascii_case(wanted));
    let within = || {
        let wanted = wanted.to_lowercase();
        names
            .iter()
            .find(|name| name.to_lowercase().contains(&wanted))
    };
    same.or_else(folded).or_else(within).cloned()
}
