use std::collections::HashSet;

use serde_json::{Map, Value, json};

use super::chat::is_truthy as truthy;

const BEFORE_CHARACTER: i64 = 0;
const AFTER_CHARACTER: i64 = 1;

/// Why an embedded character lorebook cannot be converted.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum LorebookError {
    #[error("the embedded lorebook is not a JSON object")]
    NotObject,
    #[error("the embedded lorebook has no valid entries collection")]
    InvalidEntries,
}

/// The lorebook file SillyTavern saves when it imports the lorebook a card
/// embeds, as its UI's `convertCharacterBook` builds it
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/world-info.js#L5617>):
/// each entry over the defaults of a new entry, keyed by its `id` or else its
/// place in the list, and the embedded book kept whole as `originalData`, with
/// those ids filled in. Fails when `book` is not a JSON object or its `entries`
/// field is not an array or object.
pub fn from_character_book(book: &Value) -> Result<Value, LorebookError> {
    if !book.is_object() {
        return Err(LorebookError::NotObject);
    }
    let mut original = book.clone();
    let mut entries = Map::new();
    let mut taken: HashSet<String> = HashSet::new();
    let mut items: Vec<&mut Map<String, Value>> = match original.get_mut("entries") {
        Some(Value::Array(listed)) => listed.iter_mut().filter_map(Value::as_object_mut).collect(),
        Some(Value::Object(mapped)) => mapped
            .values_mut()
            .filter_map(Value::as_object_mut)
            .collect(),
        _ => return Err(LorebookError::InvalidEntries),
    };
    for fields in &items {
        if let Some(id) = fields.get("id").filter(|id| !id.is_null()) {
            taken.insert(id_key(id));
        }
    }
    let mut used: HashSet<String> = HashSet::new();
    let mut next_id = 0usize;
    for (index, fields) in items.iter_mut().enumerate() {
        let id = match fields.get("id").filter(|id| !id.is_null()) {
            Some(existing) if used.insert(id_key(existing)) => existing.clone(),
            _ => {
                while taken.contains(&next_id.to_string()) || used.contains(&next_id.to_string()) {
                    next_id += 1;
                }
                let assigned = Value::from(next_id);
                let key = next_id.to_string();
                taken.insert(key.clone());
                used.insert(key);
                fields.insert("id".to_owned(), assigned.clone());
                next_id += 1;
                assigned
            }
        };
        entries.insert(id_key(&id), converted(fields, id, index));
    }
    Ok(json!({"entries": entries, "originalData": original}))
}

fn id_key(id: &Value) -> String {
    match id {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn template() -> Map<String, Value> {
    let defaults = json!({
        "key": [],
        "keysecondary": [],
        "comment": "",
        "content": "",
        "constant": false,
        "vectorized": false,
        "selective": true,
        "selectiveLogic": 0,
        "addMemo": false,
        "order": 100,
        "position": 0,
        "disable": false,
        "ignoreBudget": false,
        "excludeRecursion": false,
        "preventRecursion": false,
        "matchPersonaDescription": false,
        "matchCharacterDescription": false,
        "matchCharacterPersonality": false,
        "matchCharacterDepthPrompt": false,
        "matchScenario": false,
        "matchCreatorNotes": false,
        "delayUntilRecursion": 0,
        "probability": 100,
        "useProbability": true,
        "depth": 4,
        "outletName": "",
        "group": "",
        "groupOverride": false,
        "groupWeight": 100,
        "scanDepth": null,
        "caseSensitive": null,
        "matchWholeWords": null,
        "useGroupScoring": null,
        "automationId": "",
        "role": 0,
        "sticky": null,
        "cooldown": null,
        "delay": null,
        "triggers": [],
    });
    match defaults {
        Value::Object(fields) => fields,
        _ => Map::new(),
    }
}

/// The keys an entry takes from its `extensions`, with the default for a
/// missing one, in the order `convertCharacterBook` sets them.
const FROM_EXTENSIONS: [(&str, &str, Fallback); 29] = [
    ("excludeRecursion", "exclude_recursion", Fallback::False),
    ("preventRecursion", "prevent_recursion", Fallback::False),
    (
        "delayUntilRecursion",
        "delay_until_recursion",
        Fallback::False,
    ),
    ("displayIndex", "display_index", Fallback::Index),
    ("probability", "probability", Fallback::Hundred),
    ("useProbability", "useProbability", Fallback::True),
    ("depth", "depth", Fallback::Depth),
    ("selectiveLogic", "selectiveLogic", Fallback::Zero),
    ("outletName", "outlet_name", Fallback::Empty),
    ("group", "group", Fallback::Empty),
    ("groupOverride", "group_override", Fallback::False),
    ("groupWeight", "group_weight", Fallback::Hundred),
    ("scanDepth", "scan_depth", Fallback::Null),
    ("caseSensitive", "case_sensitive", Fallback::Null),
    ("matchWholeWords", "match_whole_words", Fallback::Null),
    ("useGroupScoring", "use_group_scoring", Fallback::Null),
    ("automationId", "automation_id", Fallback::Empty),
    ("role", "role", Fallback::Zero),
    ("vectorized", "vectorized", Fallback::False),
    ("sticky", "sticky", Fallback::Null),
    ("cooldown", "cooldown", Fallback::Null),
    ("delay", "delay", Fallback::Null),
    (
        "matchPersonaDescription",
        "match_persona_description",
        Fallback::False,
    ),
    (
        "matchCharacterDescription",
        "match_character_description",
        Fallback::False,
    ),
    (
        "matchCharacterPersonality",
        "match_character_personality",
        Fallback::False,
    ),
    (
        "matchCharacterDepthPrompt",
        "match_character_depth_prompt",
        Fallback::False,
    ),
    ("matchScenario", "match_scenario", Fallback::False),
    ("matchCreatorNotes", "match_creator_notes", Fallback::False),
    ("ignoreBudget", "ignore_budget", Fallback::False),
];

#[derive(Clone, Copy)]
enum Fallback {
    False,
    True,
    Zero,
    Hundred,
    Depth,
    Empty,
    Null,
    Index,
}

impl Fallback {
    fn value(self, index: usize) -> Value {
        match self {
            Self::False => false.into(),
            Self::True => true.into(),
            Self::Zero => 0.into(),
            Self::Hundred => 100.into(),
            Self::Depth => 4.into(),
            Self::Empty => "".into(),
            Self::Null => Value::Null,
            Self::Index => index.into(),
        }
    }
}

fn converted(entry: &Map<String, Value>, id: Value, index: usize) -> Value {
    let empty = Map::new();
    let extensions = entry
        .get("extensions")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let given = |key: &str| {
        extensions
            .get(key)
            .filter(|value| !value.is_null())
            .cloned()
    };
    let comment = entry
        .get("comment")
        .filter(|value| truthy(value))
        .or_else(|| entry.get("name").filter(|value| truthy(value)))
        .cloned();
    let position = given("position").unwrap_or_else(|| {
        let before = entry.get("position").and_then(Value::as_str) == Some("before_char");
        if before {
            BEFORE_CHARACTER
        } else {
            AFTER_CHARACTER
        }
        .into()
    });
    let mut out = template();
    out.insert("uid".to_owned(), id);
    put(&mut out, "key", entry.get("keys").cloned());
    let secondary = entry.get("secondary_keys").filter(|value| truthy(value));
    out.insert(
        "keysecondary".to_owned(),
        secondary.cloned().unwrap_or_else(|| json!([])),
    );
    out.insert(
        "comment".to_owned(),
        comment.clone().unwrap_or_else(|| "".into()),
    );
    put(&mut out, "content", entry.get("content").cloned());
    out.insert("constant".to_owned(), or_false(entry.get("constant")));
    if let Some(selective) = entry.get("selective").filter(|value| !value.is_null()) {
        out.insert("selective".to_owned(), or_false(Some(selective)));
    }
    put(&mut out, "order", entry.get("insertion_order").cloned());
    out.insert("position".to_owned(), position);
    let disabled = !entry.get("enabled").is_some_and(truthy);
    out.insert("disable".to_owned(), disabled.into());
    out.insert("addMemo".to_owned(), comment.is_some().into());
    for (key, from, fallback) in FROM_EXTENSIONS {
        let value = given(from)
            .or_else(|| {
                (from == "case_sensitive")
                    .then(|| entry.get("case_sensitive").filter(|value| !value.is_null()))
                    .flatten()
                    .cloned()
            })
            .unwrap_or_else(|| fallback.value(index));
        out.insert(key.to_owned(), value);
    }
    out.insert("extensions".to_owned(), Value::Object(extensions.clone()));
    let triggers = extensions.get("triggers").filter(|value| truthy(value));
    out.insert(
        "triggers".to_owned(),
        triggers.cloned().unwrap_or_else(|| json!([])),
    );
    Value::Object(out)
}

fn put(out: &mut Map<String, Value>, key: &str, value: Option<Value>) {
    if let Some(value) = value.filter(|value| !value.is_null()) {
        out.insert(key.to_owned(), value);
    }
}

fn or_false(value: Option<&Value>) -> Value {
    value
        .filter(|value| truthy(value))
        .cloned()
        .unwrap_or(false.into())
}
