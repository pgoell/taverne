//! The commands over the personas of `settings.json`, as SillyTavern's
//! `registerPersonaSlashCommands` of `public/scripts/personas.js` registers
//! them
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/personas.js#L2716>).
//!
//! SillyTavern has one selected persona for the whole browser, `user_avatar`.
//! A server has a chat at a time, so the persona a run works on is the one the
//! chat is written with, `chat_metadata.persona`, and `/persona-set` writes
//! that, as [the group's design](../../../../../docs/stscript/commands/server-data.md)
//! sets out. The persona commands that name no persona take the chat's, then
//! the selected one.

mod fields;

use serde_json::{Map, Value, json};

use super::site;
use crate::extensions::script::commands::{Act, Arg, Call, Command, Kind, is_off, is_on};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::{Value as Piped, from_json};
use crate::format::chat::thumbnail_of;
use crate::store::settings::file::Settings;
use crate::store::settings::personas::{self, Persona};

/// Which of a persona's bindings a `type=` names, `PersonaLockType`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Lock {
    /// The chat is written with this persona, `chat_metadata.persona`.
    Chat,
    /// The persona is bound to the chat's character, by a `connections` entry.
    Character,
    /// Every new chat starts with this persona, `default_persona`.
    Default,
}

impl Lock {
    fn named(name: &str) -> Option<Self> {
        match name.trim() {
            "chat" => Some(Self::Chat),
            "character" => Some(Self::Character),
            "default" => Some(Self::Default),
            _ => None,
        }
    }
}

/// How `/persona-set` looks a name up, the `mode=` of `setNameCallback`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Mode {
    /// A persona of that name, and nothing else.
    Lookup,
    /// A display name alone, which is the client's own state.
    Temp,
    /// A persona of that name, else a display name.
    All,
}

impl Mode {
    fn named(name: &str) -> Option<Self> {
        match name.trim() {
            "lookup" => Some(Self::Lookup),
            "temp" => Some(Self::Temp),
            "all" => Some(Self::All),
            _ => None,
        }
    }
}

/// The eight commands over the personas.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["persona-create"],
        shape: Shape::NONE,
        named: fields::CREATE,
        act: Act::Now(create),
    },
    Command {
        names: &["persona-update"],
        shape: Shape::NONE,
        named: fields::UPDATE,
        act: Act::Now(update),
    },
    Command {
        names: &["persona-get", "persona-data"],
        shape: Shape::NONE,
        named: &[Arg::text("persona"), Arg::text("field")],
        act: Act::Now(get),
    },
    Command {
        names: &["persona-delete"],
        shape: Shape::NONE,
        named: &[Arg::text("persona")],
        act: Act::Now(delete),
    },
    Command {
        names: &["persona-duplicate"],
        shape: Shape::NONE,
        named: &[Arg::text("persona"), Arg::text("select").of(Kind::Bool)],
        act: Act::Now(duplicate),
    },
    Command {
        names: &["persona-set", "persona", "name"],
        shape: Shape::WHOLE,
        named: &[Arg::text("mode").among(&["lookup", "temp", "all"])],
        act: Act::Now(set),
    },
    Command {
        names: &["persona-lock", "lock", "bind"],
        shape: Shape::WHOLE,
        named: &[Arg::text("type").among(&["chat", "character", "default"])],
        act: Act::Now(lock),
    },
    Command {
        names: &["persona-sync", "sync"],
        shape: Shape::WHOLE,
        named: &[Arg::text("from")],
        act: Act::Now(sync),
    },
];

/// `/persona-create name=Mara description="…"`: a new persona, whose avatar
/// key goes down the pipe. With `select=` still on, which is its default, the
/// chat is written with it from now on.
fn create(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let name = call.named.text("name").unwrap_or_default();
    if name.trim().is_empty() {
        return Err(Error::refused("/persona-create needs name="));
    }
    let now = jiff::Timestamp::now().as_millisecond();
    let avatar = fields::fresh_avatar(name.trim(), now);
    let mut made = Persona {
        avatar: avatar.clone(),
        name: name.trim().to_owned(),
        ..Persona::default()
    };
    written(call, &mut made);
    site::change_settings(call, |settings| personas::save(settings, &made))?;
    if !call.named.is_off("select") {
        site::set_metadata(call, site::PERSONA, Some(Value::from(avatar.as_str())))?;
    }
    Ok(Piped::Text(avatar))
}

/// `/persona-update persona=Mara description="…"`: the fields that were
/// named, over what the persona held. The avatar key goes down the pipe.
fn update(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let Some(mut found) = target(call)? else {
        return Ok(Piped::default());
    };
    let avatar = found.avatar.clone();
    if written(call, &mut found) {
        site::change_settings(call, |settings| personas::save(settings, &found))?;
    }
    Ok(Piped::Text(avatar))
}

/// `/persona-get persona=Mara field=description`: one field of a persona, or
/// the whole persona as JSON.
fn get(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let Some(found) = target(call)? else {
        return Ok(Piped::default());
    };
    let settings = site::settings(call)?;
    let Some(name) = call.named.text("field") else {
        return Ok(Piped::Text(
            serde_json::to_string_pretty(&Value::Object(whole(&settings, &found)))
                .unwrap_or_default(),
        ));
    };
    let name = name.trim();
    if let Some(field) = fields::field(name) {
        return Ok(Piped::Text(from_json(&field.read(&found))));
    }
    let Some(value) = whole(&settings, &found).get(name).cloned() else {
        return Ok(Piped::default());
    };
    Ok(Piped::Text(from_json(&value)))
}

/// `/persona-delete persona=Mara`: takes the persona out of the settings.
/// Answers whether there was one.
fn delete(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let Some(found) = target(call)? else {
        return Ok(Piped::Text("false".to_owned()));
    };
    let gone = site::change_settings(call, |settings| {
        personas::remove(settings, &found.avatar).is_some()
    })?;
    Ok(Piped::Text(gone.to_string()))
}

/// `/persona-duplicate persona=Mara`: a copy of the persona under a fresh
/// avatar key, which goes down the pipe. With `select=on` the chat is written
/// with the copy.
fn duplicate(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let Some(found) = target(call)? else {
        return Ok(Piped::default());
    };
    let now = jiff::Timestamp::now().as_millisecond();
    let avatar = fields::fresh_avatar(&found.name, now);
    let copy = Persona {
        avatar: avatar.clone(),
        ..found
    };
    site::change_settings(call, |settings| personas::save(settings, &copy))?;
    if call.named.is_on("select") {
        site::set_metadata(call, site::PERSONA, Some(Value::from(avatar.as_str())))?;
    }
    Ok(Piped::Text(avatar))
}

/// `/persona-set Mara` and `/persona-set mode=lookup Mara`: the chat is
/// written with that persona from now on.
///
/// SillyTavern's `mode=temp` sets a display name with no persona behind it,
/// which is the client's own state and nothing a chat file holds, so it is
/// refused here rather than written nowhere.
fn set(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let name = call.text();
    if name.trim().is_empty() {
        return Err(Error::refused("/persona-set needs a persona"));
    }
    let mode = match call.named.text("mode") {
        Some(named) => {
            Mode::named(&named).ok_or_else(|| Error::refused("mode must be lookup, temp or all"))?
        }
        None => Mode::All,
    };
    if mode == Mode::Temp {
        return Err(Error::refused(
            "a name with no persona behind it is the client's own state; use mode=lookup",
        ));
    }
    let settings = site::settings(call)?;
    let Some(found) = site::persona(call, &settings, Some(&name))? else {
        return Ok(Piped::default());
    };
    site::set_metadata(
        call,
        site::PERSONA,
        Some(Value::from(found.avatar.as_str())),
    )?;
    Ok(Piped::default())
}

/// `/persona-lock type=chat on`: reads or sets one of the persona's bindings.
/// Answers the state the binding is in once the call is done.
fn lock(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let kind = match call.named.text("type") {
        Some(named) => Lock::named(&named)
            .ok_or_else(|| Error::refused(format!("unknown lock type \"{named}\"")))?,
        None => Lock::Chat,
    };
    let settings = site::settings(call)?;
    let Some(found) = site::persona(call, &settings, None)? else {
        return Ok(Piped::default());
    };
    let held = locked(call, &settings, kind, &found)?;
    let state = call.text();
    let state = state.trim();
    if state.is_empty() {
        return Ok(Piped::Text(held.to_string()));
    }
    let wanted = match state.to_lowercase().as_str() {
        "toggle" | "t" => !held,
        _ if is_on(state) => true,
        _ if is_off(state) => false,
        _ => return Ok(Piped::default()),
    };
    set_locked(call, kind, &found, wanted)?;
    Ok(Piped::Text(wanted.to_string()))
}

/// `/persona-sync` and `/persona-sync from=Bob 0-5`: the user's messages in
/// the range are attributed to the chat's persona. Answers the empty string,
/// as SillyTavern's does.
fn sync(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let settings = site::settings(call)?;
    let Some(found) = site::persona(call, &settings, None)? else {
        return Ok(Piped::default());
    };
    let held = site::chat(call)?;
    let last = held.len().saturating_sub(1);
    let asked = call.text();
    let Some((first, end)) = range(asked.trim(), last) else {
        return Ok(Piped::default());
    };
    let only = call
        .named
        .text("from")
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty());
    let avatar = thumbnail_of("persona", &found.avatar);
    let name = found.name.clone();
    site::change_chat(call, |held| {
        let _written = held.rename_sender(first..=end, &name, &avatar, only.as_deref());
    })?;
    Ok(Piped::default())
}

/// The range `stringToRange` reads: nothing at all is every message, `3` is
/// one, and `2-5` is the messages between. `None` is a range that reads as
/// none, which SillyTavern warns about and does nothing for.
fn range(asked: &str, last: usize) -> Option<(usize, usize)> {
    if asked.is_empty() {
        return Some((0, last));
    }
    if let Some((first, end)) = asked.split_once('-') {
        let first = first.trim().parse().ok()?;
        let end = end.trim().parse().ok()?;
        return (first <= end).then_some((first, end.min(last)));
    }
    let only = asked.parse().ok()?;
    Some((only, only))
}

/// Whether the binding `kind` holds for the persona.
fn locked(
    call: &Call<'_, '_>,
    settings: &Settings,
    kind: Lock,
    found: &Persona,
) -> Result<bool, Error> {
    Ok(match kind {
        Lock::Chat => site::metadata(call, site::PERSONA)?
            .and_then(|value| value.as_str().map(str::to_owned))
            .is_some_and(|avatar| avatar == found.avatar),
        Lock::Default => {
            personas::default(settings).is_some_and(|persona| persona.avatar == found.avatar)
        }
        Lock::Character => {
            let bound = bond(call);
            personas::connections(settings, &found.avatar)
                .iter()
                .any(|held| Some(held) == bound.as_ref())
        }
    })
}

/// Writes the binding `kind` for the persona.
fn set_locked(
    call: &mut Call<'_, '_>,
    kind: Lock,
    found: &Persona,
    wanted: bool,
) -> Result<(), Error> {
    match kind {
        Lock::Chat => {
            let avatar = wanted.then(|| Value::from(found.avatar.as_str()));
            site::set_metadata(call, site::PERSONA, avatar)?;
        }
        Lock::Default => {
            let avatar = found.avatar.clone();
            site::change_settings(call, |settings| {
                if wanted {
                    let _found = personas::set_default(settings, &avatar);
                } else {
                    personas::clear_default(settings);
                }
            })?;
        }
        Lock::Character => {
            let Some(bound) = bond(call) else {
                return Ok(());
            };
            let avatar = found.avatar.clone();
            site::change_settings(call, |settings| {
                let mut held = personas::connections(settings, &avatar);
                held.retain(|one| one != &bound);
                if wanted {
                    held.push(bound.clone());
                }
                personas::set_connections(settings, &avatar, held);
            })?;
        }
    }
    Ok(())
}

/// What `/persona-lock type=character` binds to, `getCurrentConnectionObj`:
/// the chat's own character.
fn bond(call: &Call<'_, '_>) -> Option<Value> {
    let card = call.run.site().card.as_deref()?;
    Some(json!({"type": "character", "id": site::avatar(card)}))
}

/// The persona a `persona=` argument names, else the chat's own.
fn target(call: &Call<'_, '_>) -> Result<Option<Persona>, Error> {
    let settings = site::settings(call)?;
    let named = call.named.text("persona");
    site::persona(call, &settings, named.as_deref())
}

/// Writes every field the call named into `persona`, and answers whether it
/// named one.
fn written(call: &Call<'_, '_>, persona: &mut Persona) -> bool {
    let mut changed = false;
    for (key, value) in call.named.all() {
        if let Some(field) = fields::field(key)
            && let Some(text) = value.as_text()
        {
            field.write(persona, text);
            changed = true;
        }
    }
    changed
}

/// The whole persona as `/persona-get` with no `field=` writes it: the fields
/// of the table, its avatar key, whether it is the default, and what it is
/// bound to.
fn whole(settings: &Settings, found: &Persona) -> Map<String, Value> {
    let mut held = Map::new();
    held.insert("avatar".to_owned(), Value::from(found.avatar.as_str()));
    for field in fields::FIELDS {
        held.insert(field.key.to_owned(), field.read(found));
    }
    held.insert(
        "default".to_owned(),
        Value::from(personas::default(settings).is_some_and(|one| one.avatar == found.avatar)),
    );
    held.insert(
        "connections".to_owned(),
        Value::Array(personas::connections(settings, &found.avatar)),
    );
    held
}
