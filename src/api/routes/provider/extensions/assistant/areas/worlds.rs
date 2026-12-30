//! The lorebooks: their entries, read and proposed.

use serde_json::{Map, Value, json};

use super::super::change::{Applied, Field, Target};
use super::super::fields::{self, Kind, Spec};
use super::super::tools::{Ran, Refusal, tool};
use crate::api::error::{Code, Error};
use crate::api::state::Shared;
use crate::provider::backend::Tool;
use crate::store::worlds::Worlds;

/// The fields of an entry the assistant reads and writes, by the names
/// SillyTavern's lorebook files give them.
const SPEC: Spec = &[
    ("comment", Kind::Text),
    ("key", Kind::Texts),
    ("keysecondary", Kind::Texts),
    ("content", Kind::Text),
    ("constant", Kind::Flag),
    ("selective", Kind::Flag),
    ("disable", Kind::Flag),
    ("order", Kind::Whole),
    ("position", Kind::Whole),
    ("depth", Kind::Whole),
    ("probability", Kind::Whole),
    ("useProbability", Kind::Flag),
    ("excludeRecursion", Kind::Flag),
    ("preventRecursion", Kind::Flag),
    ("group", Kind::Text),
];

/// A new entry as SillyTavern's `newWorldInfoEntryTemplate` makes one, in
/// `public/scripts/world-info.js`.
fn template(uid: i64) -> Map<String, Value> {
    let template = json!({
        "uid": uid, "key": [], "keysecondary": [], "comment": "", "content": "",
        "constant": false, "vectorized": false, "selective": true, "selectiveLogic": 0,
        "addMemo": true, "order": 100, "position": 0, "disable": false,
        "excludeRecursion": false, "preventRecursion": false, "delayUntilRecursion": false,
        "probability": 100, "useProbability": true, "depth": 4, "group": "",
        "groupOverride": false, "groupWeight": 100, "scanDepth": null, "caseSensitive": null,
        "matchWholeWords": null, "useGroupScoring": null, "automationId": "", "role": null,
        "sticky": 0, "cooldown": 0, "delay": 0, "displayIndex": uid,
    });
    template.as_object().cloned().unwrap_or_default()
}

pub(in super::super) fn tools() -> Vec<Tool> {
    vec![
        tool(
            "list_lorebooks",
            "Lists every lorebook (world info file) by name, with how many entries each holds.",
            json!({"type": "object", "properties": {}}),
        ),
        tool(
            "read_lorebook",
            "Reads one lorebook: each entry's uid and the fields the assistant can change. position: 0 before the character, 1 after it, 2 top of the author's note, 3 bottom of it, 4 at `depth` in the chat, 5 before dialogue examples, 6 after dialogue examples, 7 outlet.",
            json!({
                "type": "object",
                "properties": {"lorebook": {"type": "string"}},
                "required": ["lorebook"],
            }),
        ),
        tool(
            "propose_lorebook_entry",
            "Proposes a new lorebook entry, or changes to one. A new entry needs a comment, its title, keys and content. A lorebook that does not exist yet is made with the entry. Nothing is saved until the user applies it. Give only the fields that change; a list replaces the whole list.",
            json!({
                "type": "object",
                "properties": {
                    "lorebook": {"type": "string"},
                    "uid": {"type": "integer", "description": "The entry to change. Leave it out for a new entry."},
                    "summary": {"type": "string", "description": "One sentence on what the proposal does."},
                    "fields": fields::properties(SPEC),
                },
                "required": ["lorebook", "summary", "fields"],
            }),
        ),
    ]
}

pub(in super::super) fn run(
    shared: &Shared,
    name: &str,
    arguments: &Value,
) -> Option<Result<Ran, Refusal>> {
    let ran = match name {
        "list_lorebooks" => list(shared),
        "read_lorebook" => super::text(arguments, "lorebook").and_then(|book| read(shared, &book)),
        "propose_lorebook_entry" => propose(shared, arguments),
        _ => return None,
    };
    Some(ran)
}

fn entries(stored: &Value) -> Vec<(String, i64, Map<String, Value>)> {
    let mut found: Vec<(String, i64, Map<String, Value>)> = stored
        .get("entries")
        .and_then(Value::as_object)
        .map(|entries| {
            entries
                .iter()
                .filter_map(|(key, entry)| {
                    let entry = entry.as_object()?;
                    let uid = entry
                        .get("uid")
                        .and_then(Value::as_i64)
                        .or_else(|| key.parse().ok())?;
                    Some((key.clone(), uid, entry.clone()))
                })
                .collect()
        })
        .unwrap_or_default();
    found.sort_by_key(|(_, uid, _)| *uid);
    found
}

fn with_defaults(uid: i64, entry: &Map<String, Value>) -> Map<String, Value> {
    let mut base = template(uid);
    for (key, value) in entry {
        if !value.is_null() {
            base.insert(key.clone(), value.clone());
        }
    }
    base
}

fn list(shared: &Shared) -> Result<Ran, Refusal> {
    let data = shared.data();
    let worlds = Worlds::new(data);
    let mut books = Vec::new();
    for name in worlds.names().map_err(Error::from)? {
        let count = worlds
            .stored(&name)
            .map(|stored| entries(&stored).len())
            .unwrap_or_default();
        books.push(json!({"lorebook": name, "entries": count}));
    }
    let shown = format!("Listed {} lorebooks", books.len());
    Ok(Ran::read(json!(books), shown))
}

fn read(shared: &Shared, book: &str) -> Result<Ran, Refusal> {
    let stored = Worlds::new(shared.data())
        .stored(book)
        .map_err(Error::from)?;
    let shown: Vec<Value> = entries(&stored)
        .iter()
        .map(|(_, uid, entry)| {
            let filled = with_defaults(*uid, entry);
            let mut fields = fields::view(SPEC, &filled);
            fields.insert("uid".to_owned(), json!(uid));
            Value::Object(fields)
        })
        .collect();
    Ok(Ran::read(
        json!({"lorebook": book, "entries": shown}),
        format!("Read {book}"),
    ))
}

fn uid_of(arguments: &Value) -> Option<i64> {
    arguments.get("uid").and_then(Value::as_i64)
}

fn propose(shared: &Shared, arguments: &Value) -> Result<Ran, Refusal> {
    let (summary, given) = super::proposal_of(arguments)?;
    let book = super::text(arguments, "lorebook")?;
    let uid = uid_of(arguments);
    let held = match uid {
        Some(uid) => {
            let stored = Worlds::new(shared.data())
                .stored(&book)
                .map_err(Error::from)?;
            let entry = entries(&stored)
                .into_iter()
                .find(|(_, found, _)| *found == uid)
                .map(|(_, _, entry)| with_defaults(uid, &entry))
                .ok_or_else(|| Refusal(format!("{book} has no entry {uid}")))?;
            Some(entry)
        }
        None => None,
    };
    if held.is_none() && !given.contains_key("comment") {
        return Err(Refusal::from(
            "a new entry needs a `comment`, the title the user knows it by",
        ));
    }
    let baseline = held.clone().unwrap_or_else(|| template(0));
    let fields = fields::proposed(SPEC, Some(&baseline), given)?;
    let named = held
        .as_ref()
        .and_then(|entry| entry.get("comment"))
        .or_else(|| given.get("comment"))
        .and_then(Value::as_str)
        .filter(|comment| !comment.is_empty())
        .map(str::to_owned);
    let title = match named {
        Some(comment) => format!("{book}: {comment}"),
        None => book.clone(),
    };
    Ok(Ran::proposed(
        Target::LorebookEntry {
            lorebook: book,
            uid,
        },
        title,
        summary,
        fields,
    ))
}

pub(in super::super) fn apply(
    shared: &Shared,
    book: &str,
    uid: Option<i64>,
    fields: &[Field],
) -> Result<Applied, Error> {
    let worlds = Worlds::new(shared.data());
    let saved_name = worlds.file_name(book)?;
    let mut stored = match worlds.stored(&saved_name) {
        Ok(stored) => stored,
        Err(_) if uid.is_none() && !worlds.names()?.iter().any(|name| name == &saved_name) => {
            json!({"entries": {}})
        }
        Err(failed) => return Err(failed.into()),
    };
    let found = entries(&stored);
    let (map_key, uid, held) = match uid {
        Some(uid) => {
            let (key, entry) = found
                .into_iter()
                .find(|(_, found, _)| *found == uid)
                .map(|(key, _, entry)| (key, entry))
                .ok_or_else(|| Error::new(Code::NotFound, format!("{book} has no entry {uid}")))?;
            (key, uid, Some(entry))
        }
        None => {
            let next = found.iter().map(|(_, uid, _)| uid + 1).max().unwrap_or(0);
            (next.to_string(), next, None)
        }
    };
    let checked = held.as_ref().map(|entry| with_defaults(uid, entry));
    let afters = fields::chosen(SPEC, checked.as_ref(), fields)?;
    let mut entry = held.unwrap_or_else(|| template(uid));
    entry.extend(afters);
    let entries = stored
        .get_mut("entries")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| Error::new(Code::Internal, format!("{book} holds no entries object")))?;
    entries.insert(map_key, Value::Object(entry));
    worlds.save(&saved_name, &stored)?;
    Ok(Applied { target: saved_name })
}
