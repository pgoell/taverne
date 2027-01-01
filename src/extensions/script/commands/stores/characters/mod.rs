//! The commands over the characters store, as SillyTavern's `char-*` commands
//! of `public/scripts/slash-commands.js` work
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/slash-commands.js>).

mod fields;

use serde_json::{Map, Value};

use super::site;
use crate::extensions::script::commands::{Act, Arg, Args, Call, Command, Kind};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::{Value as Piped, from_json};
use crate::format::card::Card;
use crate::format::chat::Timestamp;
use crate::store::characters::{Character, Chats};
use crate::store::chats::Folder;
use crate::store::settings::tags;

/// The seven commands over the characters store.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["char-find", "findchar"],
        shape: Shape::WHOLE,
        named: &[Arg::text("tag").of(Kind::List)],
        act: Act::Now(find),
    },
    Command {
        names: &["char-get", "char-data"],
        shape: Shape::NONE,
        named: &[Arg::text("char"), Arg::text("field")],
        act: Act::Now(get),
    },
    Command {
        names: &["char-create"],
        shape: Shape::NONE,
        named: fields::CREATE,
        act: Act::Now(create),
    },
    Command {
        names: &["char-update"],
        shape: Shape::NONE,
        named: fields::UPDATE,
        act: Act::Now(update),
    },
    Command {
        names: &["char-duplicate", "dupe"],
        shape: Shape::NONE,
        named: &[Arg::text("char")],
        act: Act::Now(duplicate),
    },
    Command {
        names: &["char-delete"],
        shape: Shape::NONE,
        named: &[Arg::text("char"), Arg::text("deleteChats").of(Kind::Bool)],
        act: Act::Now(delete),
    },
    Command {
        names: &["rename-char"],
        shape: Shape::WHOLE,
        named: &[Arg::text("chats").of(Kind::Bool)],
        act: Act::Now(rename),
    },
];

/// `/char-find Ada` and `/char-find tag=friend Ada`: the avatar key of the
/// character that name finds, or the empty string when none does.
fn find(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let name = call.text();
    let found = site::character(call, Some(&name), &wanted_tags(&call.named))?;
    Ok(Piped::Text(
        found
            .map(|found| site::avatar(&found.stem))
            .unwrap_or_default(),
    ))
}

/// `/char-get` and `/char-get char=Ada field=first_mes`: one field of a card,
/// or the whole card as JSON.
fn get(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let Some(found) = target(call)? else {
        return Ok(Piped::default());
    };
    let Some(name) = call.named.text("field") else {
        return Ok(Piped::Text(whole(&found)));
    };
    let Some(field) = fields::field(name.trim()) else {
        return Ok(Piped::default());
    };
    Ok(Piped::Text(written(&field.read(&found.card))))
}

/// `/char-create name=Ada description="…"`: a new card, whose avatar key goes
/// down the pipe.
fn create(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let name = call.named.text("name").unwrap_or_default();
    if name.trim().is_empty() {
        return Err(Error::refused("/char-create needs name="));
    }
    let mut card = Card::default();
    for (key, value) in call.named.all() {
        if let Some(field) = fields::field(key)
            && let Some(text) = value.as_text()
        {
            field.write(&mut card, text);
        }
    }
    card.name = name.trim().to_owned();
    let made = site::characters(call)
        .create(&card, None)
        .map_err(site::refused)?;
    Ok(Piped::Text(site::avatar(&made.stem)))
}

/// `/char-update char=Ada description="…"`: the fields that were named, over
/// what the card held. The avatar key goes down the pipe.
fn update(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let Some(found) = target(call)? else {
        return Ok(Piped::default());
    };
    let mut edits = call
        .named
        .all()
        .iter()
        .filter_map(|(key, value)| Some((fields::field(key)?, value.as_text()?)))
        .peekable();
    if edits.peek().is_some() {
        site::characters(call)
            .change(&found.stem, |card| {
                for (field, text) in edits {
                    field.write(card, text);
                }
            })
            .map_err(site::refused)?;
    }
    Ok(Piped::Text(site::avatar(&found.stem)))
}

/// `/char-duplicate char=Ada`: a copy of the card, whose avatar key goes down
/// the pipe.
fn duplicate(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let Some(found) = target(call)? else {
        return Ok(Piped::default());
    };
    let copy = site::characters(call)
        .duplicate(&found.stem)
        .map_err(site::refused)?;
    Ok(Piped::Text(site::avatar(&copy.stem)))
}

/// `/char-delete char=Ada deleteChats=true`: drops the card, and its chats
/// when asked. Answers `true` when there was one to drop.
fn delete(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let Some(found) = target(call)? else {
        return Ok(Piped::Text("false".to_owned()));
    };
    let chats = if call.named.is_on("deleteChats") {
        Chats::Delete
    } else {
        Chats::Keep
    };
    site::characters(call)
        .delete(&found.stem, chats)
        .map_err(site::refused)?;
    site::change_settings(call, |settings| {
        tags::forget_key(settings, &tags::character_key(&found.stem))
    })?;
    Ok(Piped::Text("true".to_owned()))
}

/// `/rename-char Ada II` and `/rename-char chats=true Ada II`: renames the
/// chat's own character, and with `chats=` writes the new name into its past
/// chats as well, or the nickname where the card has one. Answers `true` when
/// the rename happened.
fn rename(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let name = call.text();
    if name.trim().is_empty() {
        return Err(Error::refused("/rename-char needs a new name"));
    }
    let Some(found) = site::character(call, None, &[])? else {
        return Ok(Piped::Text("false".to_owned()));
    };
    if found.card.name == name.trim() {
        return Ok(Piped::Text("false".to_owned()));
    }
    let renamed = site::characters(call)
        .rename(&found.stem, name.trim())
        .map_err(site::refused)?;
    site::change_settings(call, |settings| {
        tags::rename_key(
            settings,
            &tags::character_key(&found.stem),
            &tags::character_key(&renamed.stem),
        )
    })?;
    if call.run.site().card.as_deref() == Some(found.stem.as_str()) {
        call.run.moved(renamed.stem.clone());
    }
    if call.named.is_on("chats") {
        rewrite_chats(call, &renamed)?;
    }
    Ok(Piped::Text("true".to_owned()))
}

/// `renamePastChats`, but with the nickname where the card has one, in the
/// header of every chat and on each message the character spoke.
fn rewrite_chats(call: &mut Call<'_, '_>, renamed: &Character) -> Result<(), Error> {
    let store = call.run.state().chats();
    let folder = Folder::Card(&renamed.stem);
    let now = Timestamp::from_unix_millis(jiff::Timestamp::now().as_millisecond());
    for chat in store.list(folder).map_err(site::refused)? {
        let opened = store.open(folder, &chat.file_id).map_err(site::refused)?;
        let name = renamed.card.chat_name().to_owned();
        store
            .change(folder, &chat.file_id, &opened.revision, now, |held| {
                let _has_header = held.rename_character(&name);
                Ok(())
            })
            .map_err(site::refused)?;
    }
    Ok(())
}

/// The character a `char=` argument names, else the chat's own.
fn target(call: &Call<'_, '_>) -> Result<Option<Character>, Error> {
    let named = call.named.text("char");
    site::character(call, named.as_deref(), &[])
}

/// Every `tag=` of a call, which `/char-find` filters by.
fn wanted_tags(named: &Args) -> Vec<String> {
    named
        .all()
        .iter()
        .filter(|(key, _)| key == "tag")
        .filter_map(|(_, value)| value.as_text())
        .flat_map(fields::list)
        .collect()
}

/// A field value as SillyTavern writes it into the pipe: a list joined by
/// `, `, as `/char-get field=tags` joins one, and anything else as a string.
fn written(value: &Value) -> String {
    match value {
        Value::Array(parts) => parts.iter().map(from_json).collect::<Vec<_>>().join(", "),
        value => from_json(value),
    }
}

/// The whole card as `/char-get` with no `field=` writes it: the fields of the
/// table, the avatar key, and the `chat` and `create_date` the card carries,
/// indented by two spaces as `JSON.stringify(x, null, 2)` writes it.
fn whole(found: &Character) -> String {
    let mut held = Map::new();
    held.insert("avatar".to_owned(), Value::from(site::avatar(&found.stem)));
    for field in fields::FIELDS {
        held.insert(field.key.to_owned(), field.read(&found.card));
    }
    for key in ["chat", "create_date"] {
        if let Some(value) = found.card.unknown.get(key) {
            held.insert(key.to_owned(), value.clone());
        }
    }
    serde_json::to_string_pretty(&Value::Object(held)).unwrap_or_default()
}
