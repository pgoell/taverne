use serde_json::Value as Json;

use super::{Command, change, given, settings};
use crate::extensions::script::commands::{Act, Arg, Call, is_off, is_on};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::Value;
use crate::prompt::regex::script::Script;
use crate::prompt::regex::scripts::{Character, Scripts, Sources};
use crate::store::characters::Characters;
use crate::store::settings::file::Settings;

/// Where `settings.json` keeps its own regex scripts, the list
/// `/regex-toggle` writes.
const OWN: [&str; 2] = ["extension_settings", "regex"];

/// Where `settings.json` keeps the regex presets, each a saved set of
/// script lists under an id of its own.
const PRESETS: [&str; 2] = ["extension_settings", "regex_presets"];

/// The regex scripts: running one over a text, and turning one on and off.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["regex"],
        shape: Shape::WHOLE,
        named: &[Arg::text("name").needed()],
        act: Act::Now(run),
    },
    Command {
        names: &["regex-state"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(state),
    },
    Command {
        names: &["regex-toggle"],
        shape: Shape::WHOLE,
        named: &[Arg::text("state").among(&["on", "off", "toggle"])],
        act: Act::Now(toggle),
    },
    Command {
        names: &["regex-preset"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(preset),
    },
];

/// `/regex name=Trim some text` answers the text after the script `Trim`
/// made what it makes of it. A script the folder does not hold, or one that
/// is off, leaves the text as it was, which is what SillyTavern's does.
fn run(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let text = call.text();
    let Some(wanted) = call.named.text("name") else {
        return Err(Error::refused("/regex needs name= to say which script"));
    };
    let gathered = gather(call)?;
    let Some(script) = found(&gathered, wanted.trim()) else {
        return Ok(Value::Text(text));
    };
    if script.disabled {
        return Ok(Value::Text(text));
    }
    let script = script.clone();
    let context = call.run.context().clone();
    let made = gathered.run(&script, &text, None, &context, call.run.variables());
    Ok(Value::Text(made))
}

/// `/regex-state Trim` answers whether that script is on. A script no list
/// holds answers nothing.
fn state(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let Some(wanted) = given(call) else {
        return Err(Error::refused("/regex-state needs a script name"));
    };
    let gathered = gather(call)?;
    Ok(match found(&gathered, wanted.trim()) {
        Some(script) => Value::Text((!script.disabled).to_string()),
        None => Value::default(),
    })
}

/// `/regex-toggle Trim` turns that script off when it is on and on when it
/// is off, and `state=on` or `state=off` says which outright. It answers the
/// script's name.
///
/// Only a script `settings.json` holds can be written. One that travels with
/// a card or a preset is turned down and said where it came from, because
/// its list belongs to that file rather than to the settings.
fn toggle(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let Some(wanted) = given(call) else {
        return Err(Error::refused("/regex-toggle needs a script name"));
    };
    let wanted = wanted.trim().to_owned();
    let asked = call.named.text("state").unwrap_or_default();
    let held = settings(call)?;
    let own = Scripts::new(Script::list(held.at(&OWN)));
    if found(&own, &wanted).is_none() {
        let elsewhere = found(&gather(call)?, &wanted).is_some();
        return Err(Error::refused(if elsewhere {
            format!(
                "the regex script {wanted:?} travels with a card or a preset, so the settings cannot turn it off"
            )
        } else {
            format!("no regex script {wanted:?}")
        }));
    }
    let answered = wanted.clone();
    change(call, |settings| {
        let mut scripts = listed(settings);
        for script in &mut scripts {
            if !script["scriptName"]
                .as_str()
                .is_some_and(|name| name.eq_ignore_ascii_case(&wanted))
            {
                continue;
            }
            let on = script["disabled"] != Json::Bool(true);
            let off = if is_on(&asked) {
                false
            } else if is_off(&asked) {
                true
            } else {
                on
            };
            script["disabled"] = Json::Bool(off);
        }
        settings.set(&OWN, Json::Array(scripts));
        Ok(())
    })?;
    Ok(Value::Text(answered))
}

/// `/regex-preset` answers the id of the regex preset in force, and
/// `/regex-preset Terse` selects the preset of that id or name and puts its
/// scripts in place.
///
/// A preset that carries scripts for a card or for a chat completion preset
/// is turned down, because those lists live in those files rather than in
/// the settings, so selecting it here would leave half of it unapplied.
fn preset(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let held = settings(call)?;
    let presets = held
        .at(&PRESETS)
        .and_then(Json::as_array)
        .cloned()
        .unwrap_or_default();
    let Some(wanted) = given(call) else {
        let selected = presets
            .iter()
            .find(|preset| preset["isSelected"] == Json::Bool(true));
        return Ok(Value::Text(
            selected
                .and_then(|preset| preset["id"].as_str())
                .unwrap_or_default()
                .to_owned(),
        ));
    };
    let wanted = wanted.trim();
    let same = |value: &Json| {
        value
            .as_str()
            .is_some_and(|held| held.eq_ignore_ascii_case(wanted))
    };
    let Some(found) = presets
        .iter()
        .find(|preset| same(&preset["id"]) || same(&preset["name"]))
    else {
        return Ok(Value::default());
    };
    for (key, whose) in [("scoped", "a card"), ("preset", "a chat completion preset")] {
        if found[key].as_array().is_some_and(|list| !list.is_empty()) {
            return Err(Error::refused(format!(
                "the regex preset {wanted:?} carries scripts for {whose}, which the settings cannot put in place"
            )));
        }
    }
    let id = found["id"].as_str().unwrap_or_default().to_owned();
    let Json::Array(global) = found["global"].clone() else {
        return Err(Error::refused(format!(
            "the regex preset {wanted:?} holds no list of scripts"
        )));
    };
    let answered = id.clone();
    change(call, |settings| {
        let mut presets = settings
            .at(&PRESETS)
            .and_then(Json::as_array)
            .cloned()
            .unwrap_or_default();
        for preset in &mut presets {
            let selected = preset["id"].as_str() == Some(id.as_str());
            preset
                .as_object_mut()
                .ok_or_else(|| Error::refused("one of the regex presets is malformed"))?
                .insert("isSelected".to_owned(), Json::Bool(selected));
        }
        settings.set(&PRESETS, Json::Array(presets));
        settings.set(&OWN, Json::Array(global));
        Ok(())
    })?;
    Ok(Value::Text(answered))
}

/// The scripts `settings.json` holds, as the JSON a write puts back.
fn listed(settings: &Settings) -> Vec<Json> {
    settings
        .at(&OWN)
        .and_then(Json::as_array)
        .cloned()
        .unwrap_or_default()
}

/// The script of that name, matched without case as SillyTavern's
/// `equalsIgnoreCaseAndAccents` matches one.
fn found<'a>(scripts: &'a Scripts, wanted: &str) -> Option<&'a Script> {
    scripts
        .scripts()
        .iter()
        .find(|script| script.name.eq_ignore_ascii_case(wanted))
}

/// Every script the run can see: the settings' own, and the card's once the
/// settings allow that card's.
///
/// A preset's scripts are left out, because the preset a script run belongs
/// to is the one the next prompt picks rather than one the run names.
fn gather(call: &Call<'_, '_>) -> Result<Scripts, Error> {
    let held = settings(call)?;
    let card = call.run.site().card.as_ref().and_then(|stem| {
        let character = Characters::new(call.run.state().data().clone())
            .read(stem)
            .ok()?;
        Some((format!("{stem}.png"), character))
    });
    Ok(Scripts::gather(&Sources {
        settings: &held,
        character: card.as_ref().map(|(avatar, character)| Character {
            avatar,
            card: &character.card,
        }),
        preset: None,
    }))
}
