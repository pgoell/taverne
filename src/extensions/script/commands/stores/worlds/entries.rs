//! The four commands over the entries of one lorebook.

use serde_json::{Map, Value};

use super::fields;
use crate::extensions::script::commands::{Act, Arg, Call, Command};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::{Value as Piped, from_json};

/// `/createentry`, `/findentry`, `/getentryfield` and `/setentryfield`.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["createentry", "createlore", "createwi"],
        shape: Shape::WHOLE,
        named: &[Arg::text("file").needed(), Arg::text("key")],
        act: Act::Now(create),
    },
    Command {
        names: &["findentry", "findlore", "findwi"],
        shape: Shape::WHOLE,
        named: &[Arg::text("file").needed(), Arg::text("field")],
        act: Act::Now(find),
    },
    Command {
        names: &["getentryfield", "getlorefield", "getwifield"],
        shape: Shape::WHOLE,
        named: &[Arg::text("file").needed(), Arg::text("field")],
        act: Act::Now(get),
    },
    Command {
        names: &["setentryfield", "setlorefield", "setwifield"],
        shape: Shape::WHOLE,
        named: &[
            Arg::text("file").needed(),
            Arg::text("uid").needed(),
            Arg::text("field"),
        ],
        act: Act::Now(set),
    },
];

/// `/createentry file=Atlas key=engine The engine fills a hall.`: a new entry
/// of the book, whose uid goes down the pipe.
///
/// With `key=` the entry also takes that key as its title, as SillyTavern sets
/// `addMemo` and `comment` for one.
fn create(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let name = named_file(call)?;
    let Some(mut stored) = super::book(call, &name)? else {
        return Ok(Piped::default());
    };
    let Some(uid) = super::free_uid(&stored) else {
        return Err(Error::refused("the book holds no free uid"));
    };
    let mut made = fields::template(uid);
    made["displayIndex"] = Value::from(super::held(&stored).len());
    if let Some(key) = call.named.text("key").filter(|key| !key.is_empty()) {
        made["key"] = fields::list(&key);
        made["addMemo"] = Value::Bool(true);
        made["comment"] = Value::from(key.as_str());
    }
    let content = call.text();
    if !content.is_empty() {
        made["content"] = Value::from(content.as_str());
    }
    entries_of(&mut stored)?.insert(uid.to_string(), made);
    super::save(call, &name, &stored)?;
    Ok(Piped::Text(uid.to_string()))
}

/// `/findentry file=Atlas field=key engine`: the uid of the entry whose field
/// holds that text, or the empty string when none does.
///
/// SillyTavern ranks the book with Fuse at a threshold of 0.3, whose scores a
/// server cannot reproduce; this answers the first entry whose field holds the
/// text, without regard to case, preferring one that holds it whole.
fn find(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let name = named_file(call)?;
    let field = call.named.text("field").unwrap_or_else(|| "key".to_owned());
    let wanted = call.text();
    let Some(stored) = super::book(call, &name)? else {
        return Ok(Piped::default());
    };
    let entries = super::held(&stored);
    if entries.is_empty() {
        return Ok(Piped::default());
    }
    let wanted = read_as(&field, wanted.trim());
    let hit = |whole: bool| {
        entries.values().find(|entry| {
            searched(entry, field.trim())
                .iter()
                .any(|held| matched(held, &wanted, whole))
        })
    };
    let Some(found) = hit(true).or_else(|| hit(false)) else {
        return Ok(Piped::default());
    };
    Ok(Piped::Text(super::wrote_uid(found)))
}

/// `/getentryfield file=Atlas field=content 0`: one field of the entry, or
/// the empty string when the book, the entry or the field is not there.
fn get(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let name = named_file(call)?;
    let field = call
        .named
        .text("field")
        .unwrap_or_else(|| "content".to_owned());
    let uid = call.text();
    let Some(stored) = super::book(call, &name)? else {
        return Ok(Piped::default());
    };
    let Some(found) = super::entry(&stored, uid.trim()) else {
        return Ok(Piped::default());
    };
    let Some(known) = fields::field(field.trim()) else {
        return Ok(Piped::default());
    };
    let value = read_filter(found, known.name)
        .or_else(|| found.get(known.name).cloned())
        .unwrap_or_else(|| known.default());
    if value.is_null() {
        return Ok(Piped::default());
    }
    if let Value::Array(parts) = &value {
        return Ok(Piped::Text(
            serde_json::to_string(parts).unwrap_or_default(),
        ));
    }
    Ok(Piped::Text(from_json(&value)))
}

/// `/setentryfield file=Atlas uid=0 field=content The engine fills a hall.`:
/// writes one field of the entry, reading the text as the field's own type.
fn set(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let name = named_file(call)?;
    let Some(uid) = call.named.text("uid") else {
        return Err(Error::refused("/setentryfield needs uid="));
    };
    let field = call
        .named
        .text("field")
        .unwrap_or_else(|| "content".to_owned());
    if !call.has_unnamed {
        return Err(Error::refused("/setentryfield needs a value"));
    }
    let value = unescaped(&call.text());
    let Some(mut stored) = super::book(call, &name)? else {
        return Ok(Piped::default());
    };
    let Some(key) = super::key_of(&stored, uid.trim()) else {
        return Ok(Piped::default());
    };
    let Some(known) = fields::field(field.trim()) else {
        return Ok(Piped::default());
    };
    let entry = entries_of(&mut stored)?
        .get_mut(&key)
        .and_then(Value::as_object_mut)
        .ok_or_else(|| Error::refused(format!("the entry {key} of the book is malformed")))?;
    if fields::FILTER.contains(&known.name) {
        write_filter(entry, known.name, &value);
    } else {
        let written = known.written(&value, entry.get(known.name));
        entry.insert(known.name.to_owned(), written);
    }
    super::save(call, &name, &stored)?;
    Ok(Piped::default())
}

/// The entries of a book, to write one.
fn entries_of(stored: &mut Value) -> Result<&mut Map<String, Value>, Error> {
    stored
        .get_mut("entries")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| Error::refused("the entries of the book are malformed"))
}

/// The three fields that stand for parts of `characterFilter`, read out of
/// the object the entry keeps them in.
fn read_filter(entry: &Value, field: &str) -> Option<Value> {
    let filter = entry.get("characterFilter")?;
    match field {
        "characterFilterNames" => filter.get("names").cloned(),
        "characterFilterTags" => filter.get("tags").cloned(),
        "characterFilterExclude" => filter.get("isExclude").cloned(),
        _ => None,
    }
}

/// Writes one of those three, making the object when the entry has none, as
/// `createCharacterFilterFieldObjectIfNeeded` makes it.
fn write_filter(entry: &mut Map<String, Value>, field: &str, value: &str) {
    let filter = entry.entry("characterFilter").or_insert(Value::Null);
    if !filter.is_object() {
        *filter = serde_json::json!({
            "isExclude": false,
            "names": [],
            "tags": [],
        });
    }
    match field {
        "characterFilterNames" => filter["names"] = fields::list(value),
        "characterFilterTags" => filter["tags"] = fields::list(value),
        _ => filter["isExclude"] = Value::Bool(crate::extensions::script::commands::is_on(value)),
    }
}

/// The strings `/findentry` holds its text against: a list's parts, and
/// anything else as one string.
fn searched(entry: &Value, field: &str) -> Vec<String> {
    let found = read_filter(entry, field).or_else(|| entry.get(field).cloned());
    match found {
        Some(Value::Array(parts)) => parts.iter().map(from_json).collect(),
        Some(value) => vec![from_json(&value)],
        None => Vec::new(),
    }
}

/// The text `/findentry` looks for: `on` and `off` become `true` and `false`
/// for a field that holds a flag, as SillyTavern rewrites them.
fn read_as(field: &str, wanted: &str) -> String {
    let flag = fields::field(field.trim())
        .is_some_and(|known| known.default().is_boolean() || known.kind == fields::Kind::Flag);
    if !flag {
        return wanted.to_owned();
    }
    if crate::extensions::script::commands::is_on(wanted) {
        return "true".to_owned();
    }
    if crate::extensions::script::commands::is_off(wanted) {
        return "false".to_owned();
    }
    wanted.to_owned()
}

fn matched(held: &str, wanted: &str, whole: bool) -> bool {
    let held = held.to_lowercase();
    let wanted = wanted.to_lowercase();
    if whole {
        held == wanted
    } else {
        !wanted.is_empty() && held.contains(&wanted)
    }
}

/// The `file=` of a call, which every entry command needs.
fn named_file(call: &Call<'_, '_>) -> Result<String, Error> {
    call.named
        .text("file")
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .ok_or_else(|| Error::refused("a lorebook name is needed in file="))
}

/// `value.replace(/\\([{}|])/g, '$1')` of `setEntryFieldCallback`: a brace or
/// a pipe the script escaped goes in as the character itself.
fn unescaped(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(char) = chars.next() {
        if char == '\\' && matches!(chars.peek(), Some('{' | '}' | '|')) {
            continue;
        }
        out.push(char);
    }
    out
}
