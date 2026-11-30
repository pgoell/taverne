//! The five commands that name a lorebook: the global selection, and the
//! books the chat, the character and the persona bring.

use serde_json::Value;

use super::site;
use crate::extensions::script::commands::{Act, Call, Command, is_off, is_on};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::Value as Piped;
use crate::store::settings::file::Settings;
use crate::store::settings::personas;
use crate::store::worlds;

/// The extra books a character brings, `world_info.charLore` of SillyTavern's
/// `public/scripts/world-info.js`.
const CHAR_LORE: [&str; 2] = ["world_info", "charLore"];

/// Which of a character's books `/getcharbook` answers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Kind {
    /// The one the card names in `extensions.world`, answered on its own.
    Primary,
    /// The ones `world_info.charLore` adds, answered as a JSON list.
    Additional,
    /// Both, as a JSON list.
    All,
}

impl Kind {
    fn named(name: &str) -> Option<Self> {
        match name.trim().to_lowercase().as_str() {
            "" | "primary" => Some(Self::Primary),
            "additional" => Some(Self::Additional),
            "all" => Some(Self::All),
            _ => None,
        }
    }
}

/// What `state=` asks of a book in the global selection.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum State {
    On,
    Off,
    Toggle,
}

/// `/world`, `/getglobalbooks`, `/getchatbook`, `/getcharbook` and
/// `/getpersonabook`.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["world"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(world),
    },
    Command {
        names: &["getglobalbooks", "getgloballore", "getglobalwi"],
        shape: Shape::NONE,
        named: &[],
        act: Act::Now(global),
    },
    Command {
        names: &["getchatbook", "getchatlore", "getchatwi"],
        shape: Shape::NONE,
        named: &[],
        act: Act::Now(chat_book),
    },
    Command {
        names: &["getcharbook", "getcharlore", "getcharwi"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(char_book),
    },
    Command {
        names: &["getpersonabook", "getpersonalore", "getpersonawi"],
        shape: Shape::NONE,
        named: &[],
        act: Act::Now(persona_book),
    },
];

/// `/world Atlas`, `/world state=off Atlas` and `/world`: turns the books on
/// or off in the global selection, or turns every one off when it is given no
/// name, as `onWorldInfoChange` does.
fn world(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let asked = call.text();
    let asked = asked.trim();
    let state = match call.named.text("state") {
        Some(named) if is_off(&named) => State::Off,
        Some(named) if named.trim().eq_ignore_ascii_case("toggle") => State::Toggle,
        Some(named) if is_on(&named) || named.trim().is_empty() => State::On,
        Some(named) => {
            return Err(Error::refused(format!("unknown world state \"{named}\"")));
        }
        None => State::On,
    };
    if asked.is_empty() {
        site::change_settings(call, |settings| worlds::set_global(settings, &[]))?;
        return Ok(Piped::default());
    }
    let known = book_names(call)?;
    let wanted: Vec<String> = asked
        .split(',')
        .filter_map(|name| {
            let name = name.trim();
            known
                .iter()
                .find(|held| site::same_name(held, name))
                .cloned()
        })
        .collect();
    site::change_settings(call, |settings| {
        let mut picked = worlds::global(settings);
        for name in &wanted {
            let held = picked.iter().position(|one| one == name);
            match (state, held) {
                (State::Off | State::Toggle, Some(at)) => {
                    picked.remove(at);
                }
                (State::On, _) | (State::Toggle, None) => picked.push(name.clone()),
                (State::Off, None) => {}
            }
        }
        worlds::set_global(settings, &picked);
    })?;
    Ok(Piped::default())
}

/// `/getglobalbooks`: the books picked for every chat, as a JSON list.
fn global(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let picked = worlds::global(&site::settings(call)?);
    Ok(Piped::Text(
        serde_json::to_string(&picked).unwrap_or_default(),
    ))
}

/// `/getchatbook` and `/getchatbook name=Atlas create=false`: the book bound
/// to this chat, making one when the chat has none, which is what it does
/// unless `create=` says otherwise.
fn chat_book(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let known = book_names(call)?;
    if let Some(held) = site::metadata(call, site::WORLD)?
        .and_then(|value| value.as_str().map(str::to_owned))
        .filter(|name| known.iter().any(|one| one == name))
    {
        return Ok(Piped::Text(held));
    }
    if call.named.is_off("create") {
        return Ok(Piped::default());
    }
    let about = format!("Chat Book {}", call.run.site().chat);
    let name = fresh_book(call, &about)?;
    site::set_metadata(call, site::WORLD, Some(Value::from(name.as_str())))?;
    Ok(Piped::Text(name))
}

/// `/getcharbook type=all Ada`: the books the character brings.
fn char_book(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let kind = match call.named.text("type") {
        Some(named) => Kind::named(&named)
            .ok_or_else(|| Error::refused("type must be primary, additional or all"))?,
        None => Kind::Primary,
    };
    let named = call.text();
    let Some(found) = site::character(call, Some(&named), &[])? else {
        return Ok(Piped::default());
    };
    let primary = found.card.extensions.world.clone();
    let settings = site::settings(call)?;
    let mut books = Vec::new();
    if kind == Kind::All || (kind == Kind::Primary && !primary.is_empty()) {
        books.push(primary.clone());
    }
    if kind == Kind::All || kind == Kind::Additional {
        books.extend(extra_books(&settings, &found.stem));
    }
    books.retain(|name| !name.is_empty());
    if books.is_empty() && is_on(&call.named.text("create").unwrap_or_default()) {
        let about = format!("Character Book {}", found.card.name);
        let name = fresh_book(call, &about)?;
        if kind == Kind::Additional {
            let stem = found.stem.clone();
            let added = name.clone();
            site::change_settings(call, |settings| add_extra_book(settings, &stem, &added))?;
        } else {
            let mut card = found.card.clone();
            card.extensions.world = name.clone();
            site::characters(call)
                .edit(&found.stem, &card)
                .map_err(site::refused)?;
        }
        books.push(name);
    }
    if kind == Kind::Primary {
        return Ok(Piped::Text(books.first().cloned().unwrap_or_default()));
    }
    books.dedup();
    Ok(Piped::Text(
        serde_json::to_string(&books).unwrap_or_default(),
    ))
}

/// `/getpersonabook` and `/getpersonabook create=true`: the book the chat's
/// persona brings.
fn persona_book(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let settings = site::settings(call)?;
    let Some(found) = site::persona(call, &settings, None)? else {
        return Ok(Piped::default());
    };
    if !found.lorebook.is_empty() {
        return Ok(Piped::Text(found.lorebook));
    }
    if !is_on(&call.named.text("create").unwrap_or_default()) {
        return Ok(Piped::default());
    }
    let about = format!("Persona Book {}", found.name);
    let name = fresh_book(call, &about)?;
    let mut written = found;
    written.lorebook = name.clone();
    site::change_settings(call, |settings| personas::save(settings, &written))?;
    Ok(Piped::Text(name))
}

/// The book a `create=` makes: the `name=` it was given when no book has it,
/// else a name from `about`, as `createWorldWithName` makes one.
fn fresh_book(call: &mut Call<'_, '_>, about: &str) -> Result<String, Error> {
    let name = match call.named.text("name").filter(|name| !name.is_empty()) {
        Some(wanted) => {
            if book_names(call)?.iter().any(|held| held == &wanted) {
                return Err(Error::refused(
                    "this World Info file name is already in use",
                ));
            }
            wanted
        }
        None => super::free_name(call, &super::fallback_name(about))?,
    };
    super::create(call, &name)?;
    Ok(name)
}

/// The name of every lorebook the folder holds.
fn book_names(call: &Call<'_, '_>) -> Result<Vec<String>, Error> {
    let data = call.run.state().data().clone();
    crate::store::worlds::Worlds::new(&data)
        .names()
        .map_err(site::refused)
}

/// The extra books `world_info.charLore` gives the character `stem`.
fn extra_books(settings: &Settings, stem: &str) -> Vec<String> {
    settings
        .at(&CHAR_LORE)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|held| held.get("name").and_then(Value::as_str) == Some(stem))
        .and_then(|held| held.get("extraBooks"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

/// Adds one extra book to `world_info.charLore` for the character `stem`,
/// making its entry when there is none, as `charUpdateAddAuxWorld` does.
fn add_extra_book(settings: &mut Settings, stem: &str, name: &str) {
    let mut held: Vec<Value> = settings
        .at(&CHAR_LORE)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let found = held
        .iter_mut()
        .find(|one| one.get("name").and_then(Value::as_str) == Some(stem));
    match found {
        Some(one) => {
            let mut books = extra_of(one);
            if !books.iter().any(|held| held == name) {
                books.push(name.to_owned());
            }
            one["extraBooks"] = Value::Array(books.into_iter().map(Value::from).collect());
        }
        None => held.push(serde_json::json!({
            "name": stem,
            "extraBooks": [name],
        })),
    }
    settings.set(&CHAR_LORE, Value::Array(held));
}

fn extra_of(one: &Value) -> Vec<String> {
    one.get("extraBooks")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}
