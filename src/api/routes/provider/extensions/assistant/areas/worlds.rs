//! The lorebooks: their entries, read and proposed.

use std::io;

use serde_json::{Map, Value, json};

use super::super::change::{Applied, Field, Target};
use super::super::fields::{self, Spec, flag, text, texts, whole};
use super::super::tools::{Ran, Refusal, tool};
use crate::api::error::{Code, Error};
use crate::api::state::Shared;
use crate::provider::backend::Tool;
use crate::store::worlds::{self, Worlds, WorldsError};

const POSITIONS: &[i64] = &[0, 1, 2, 3, 4, 5, 6, 7];
const LOGICS: &[i64] = &[0, 1, 2, 3];
const ROLES: &[i64] = &[0, 1, 2];

/// The fields of an entry the assistant reads and writes, by the names and
/// defaults SillyTavern's lorebook files give them.
const SPEC: Spec = &[
    text("comment").description("Entry title shown to the user."),
    texts("key").description("Full list of primary trigger keywords."),
    texts("keysecondary").description("Full list of secondary filter keywords."),
    text("content").description("Factual prose injected into the prompt when triggered."),
    flag("constant").description("Always inject regardless of keys."),
    flag("selective")
        .default_flag(true)
        .description("Require secondary keys to match per selectiveLogic."),
    whole("selectiveLogic")
        .default_whole(0)
        .allowed(LOGICS)
        .description("0 AND ANY, 1 NOT ALL, 2 NOT ANY, 3 AND ALL."),
    flag("disable").description("When true, the entry never activates."),
    whole("order")
        .default_whole(100)
        .description("Insertion priority order."),
    whole("position")
        .default_whole(0)
        .allowed(POSITIONS)
        .description("0 before char, 1 after char, 2 before AN, 3 after AN, 4 at depth, 5 before examples, 6 after examples, 7 outlet."),
    whole("depth")
        .default_whole(4)
        .description("Chat depth when position is 4."),
    whole("role")
        .default_whole(0)
        .allowed(ROLES)
        .description("Role when position is 4: 0 system, 1 user, 2 assistant."),
    text("outletName").description("Outlet name when position is 7."),
    whole("probability")
        .default_whole(100)
        .description("Trigger probability percentage (0-100)."),
    flag("useProbability")
        .default_flag(true)
        .description("Whether probability is rolled."),
    flag("excludeRecursion").description("Entry is not triggered by other entries."),
    flag("preventRecursion").description("Entry does not trigger other entries."),
    flag("ignoreBudget").description("Inject even if the lorebook token budget is full."),
    whole("sticky").description("Keep active for N messages after trigger."),
    whole("cooldown").description("Wait N messages before re-triggering."),
    whole("delay").description("Do not trigger until at least N messages exist."),
    text("group").description("Inclusion group name."),
];

/// A new entry as SillyTavern's `newWorldInfoEntryTemplate` makes one, in
/// `public/scripts/world-info.js`.
fn template(uid: i64) -> Map<String, Value> {
    let template = json!({
        "uid": uid, "key": [], "keysecondary": [], "comment": "", "content": "",
        "constant": false, "vectorized": false, "selective": true, "selectiveLogic": 0,
        "addMemo": true, "order": 100, "position": 0, "disable": false,
        "ignoreBudget": false, "excludeRecursion": false, "preventRecursion": false,
        "delayUntilRecursion": false, "probability": 100, "useProbability": true,
        "depth": 4, "outletName": "", "group": "", "groupOverride": false,
        "groupWeight": 100, "scanDepth": null, "caseSensitive": null,
        "matchWholeWords": null, "useGroupScoring": null, "automationId": "",
        "role": 0, "sticky": 0, "cooldown": 0, "delay": 0, "displayIndex": uid,
    });
    template.as_object().cloned().unwrap_or_default()
}

pub(in super::super) fn tools() -> Vec<Tool> {
    vec![
        tool(
            "list_lorebooks",
            "Lists every lorebook (world info file) by name with entry counts, and lists which lorebooks are enabled globally.",
            json!({"type": "object", "properties": {}}),
        ),
        tool(
            "read_lorebook",
            "Reads one lorebook: each entry's uid and editable fields. Supports optional `search`, `offset` and `limit` for large lorebooks. position: 0 before char, 1 after char, 2 top of AN, 3 bottom of AN, 4 at depth, 5 before examples, 6 after examples, 7 outlet.",
            json!({
                "type": "object",
                "properties": {
                    "lorebook": {"type": "string"},
                    "search": {"type": "string", "description": "Optional substring filter over title, keys and content."},
                    "offset": {"type": "integer", "description": "Entries to skip (default 0)."},
                    "limit": {"type": "integer", "description": "Maximum entries to return."}
                },
                "required": ["lorebook"],
            }),
        ),
        tool(
            "propose_lorebook_entry",
            "Proposes a new lorebook entry, or changes to one. A new entry needs a `comment` (title), keys and content. A lorebook that does not exist yet is made with the entry. Nothing is saved until the user applies it. Give only the fields that change; a list replaces the whole list.",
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
        "read_lorebook" => read(shared, arguments),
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
    let global = shared
        .settings()
        .map(|settings| worlds::global(&settings))
        .unwrap_or_default();
    let mut books = Vec::new();
    for name in worlds.names().map_err(Error::from)? {
        let count = worlds
            .stored(&name)
            .map(|stored| entries(&stored).len())
            .unwrap_or_default();
        let is_global = global.iter().any(|selected| selected == &name);
        books.push(json!({"lorebook": name, "entries": count, "global": is_global}));
    }
    let shown = format!("Listed {} lorebooks", books.len());
    Ok(Ran::read(
        json!({"lorebooks": books, "global": global}),
        shown,
    ))
}

fn matches_search(entry: &Map<String, Value>, needle: &str) -> bool {
    let contains = |text: &str| text.to_lowercase().contains(needle);
    let in_text = |key: &str| entry.get(key).and_then(Value::as_str).is_some_and(contains);
    let in_list = |key: &str| {
        entry
            .get(key)
            .and_then(Value::as_array)
            .is_some_and(|items| items.iter().filter_map(Value::as_str).any(contains))
    };
    in_text("comment") || in_text("content") || in_list("key") || in_list("keysecondary")
}

fn read(shared: &Shared, arguments: &Value) -> Result<Ran, Refusal> {
    let book = super::text(arguments, "lorebook")?;
    let stored = Worlds::new(shared.data())
        .stored(&book)
        .map_err(Error::from)?;
    let needle = super::opt_text(arguments, "search").map(|s| s.to_lowercase());
    let offset = arguments
        .get("offset")
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or(0);
    let limit = arguments
        .get("limit")
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok());
    let all: Vec<(i64, Map<String, Value>)> = entries(&stored)
        .into_iter()
        .filter(|(_, _, entry)| needle.as_deref().is_none_or(|n| matches_search(entry, n)))
        .map(|(_, uid, entry)| (uid, entry))
        .collect();
    let total = all.len();
    let shown: Vec<Value> = all
        .into_iter()
        .skip(offset)
        .take(limit.unwrap_or(usize::MAX))
        .map(|(uid, entry)| {
            let filled = with_defaults(uid, &entry);
            let mut fields = fields::view(SPEC, &filled);
            fields.insert("uid".to_owned(), json!(uid));
            Value::Object(fields)
        })
        .collect();
    Ok(Ran::read(
        json!({"lorebook": book, "total": total, "entries": shown}),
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
    let comment_blank = given
        .get("comment")
        .and_then(Value::as_str)
        .is_some_and(|comment| comment.trim().is_empty());
    if held.is_none() && (!given.contains_key("comment") || comment_blank) {
        return Err(Refusal::from(
            "a new entry needs a non-empty `comment`, the title the user knows it by",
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
    let is_new_book = uid.is_none() && Worlds::new(shared.data()).stored(&book).is_err();
    let hint = is_new_book.then(|| {
        format!(
            "Lorebook {book:?} is new. Link it to a character's `world` field or enable it globally so it activates in chats."
        )
    });
    Ok(Ran::proposed_with_note(
        Target::LorebookEntry {
            lorebook: book,
            uid,
        },
        title,
        summary,
        fields,
        hint,
    ))
}

fn stored_or_new(worlds: &Worlds<'_>, book: &str, creating: bool) -> Result<Value, Error> {
    match worlds.stored(book) {
        Ok(stored) => Ok(stored),
        Err(WorldsError::Io { source, .. })
            if creating && source.kind() == io::ErrorKind::NotFound =>
        {
            Ok(json!({"entries": {}}))
        }
        Err(failed) => Err(failed.into()),
    }
}

pub(in super::super) fn apply(
    shared: &Shared,
    book: &str,
    uid: Option<i64>,
    fields: &[Field],
) -> Result<Applied, Error> {
    let worlds = Worlds::new(shared.data());
    let saved_name = worlds.file_name(book)?;
    let mut stored = stored_or_new(&worlds, &saved_name, uid.is_none())?;
    let found = entries(&stored);
    let (map_key, uid, held) = match uid {
        Some(uid) => {
            let (key, _, entry) = found
                .into_iter()
                .find(|(_, found, _)| *found == uid)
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
    super::require_text(
        &afters,
        "comment",
        held.is_none(),
        "a new lorebook entry needs a `comment`",
    )?;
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
