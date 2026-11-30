//! The characters, as the assistant reads them and proposes changes to them.

use serde_json::{Map, Value, json};

use super::change::{Applied, Field, Target};
use super::tools::{Ran, Refusal, tool};
use crate::api::error::{Code, Error};
use crate::api::routes::characters::cards::{cards, changed};
use crate::api::state::Shared;
use crate::format::card::Card;
use crate::provider::backend::Tool;

/// The fields of a V2 card's `data` the assistant reads and writes, each with
/// whether it holds a list of texts rather than one text.
const FIELDS: [(&str, bool); 13] = [
    ("name", false),
    ("description", false),
    ("personality", false),
    ("scenario", false),
    ("first_mes", false),
    ("mes_example", false),
    ("alternate_greetings", true),
    ("tags", true),
    ("creator_notes", false),
    ("system_prompt", false),
    ("post_history_instructions", false),
    ("creator", false),
    ("character_version", false),
];

fn listed(key: &str) -> Option<bool> {
    FIELDS
        .iter()
        .find(|(name, _)| *name == key)
        .map(|(_, list)| *list)
}

/// The tools this area offers.
pub(super) fn tools() -> Vec<Tool> {
    let properties: Map<String, Value> = FIELDS
        .iter()
        .map(|(key, list)| {
            let schema = if *list {
                json!({"type": "array", "items": {"type": "string"}})
            } else {
                json!({"type": "string"})
            };
            ((*key).to_owned(), schema)
        })
        .collect();
    vec![
        tool(
            "list_characters",
            "Lists every character: its card id, its name and its tags.",
            json!({"type": "object", "properties": {}}),
        ),
        tool(
            "read_character",
            "Reads one character's card: every field the assistant can change.",
            json!({
                "type": "object",
                "properties": {"card": {"type": "string", "description": "The card id list_characters gives."}},
                "required": ["card"],
            }),
        ),
        tool(
            "propose_character",
            "Proposes a new character, or changes to an existing one. Nothing is saved: the user sees each field before and after, picks the ones to keep and applies them. Give only the fields that change, each in full. A list field replaces the whole list.",
            json!({
                "type": "object",
                "properties": {
                    "card": {"type": "string", "description": "The card id of the character to change. Leave it out to propose a new character."},
                    "summary": {"type": "string", "description": "One sentence on what the proposal does, for the user."},
                    "fields": {"type": "object", "properties": properties, "additionalProperties": false},
                },
                "required": ["summary", "fields"],
            }),
        ),
    ]
}

/// Runs `name` when it is one of this area's tools.
pub(super) fn run(shared: &Shared, name: &str, arguments: &Value) -> Option<Result<Ran, Refusal>> {
    let ran = match name {
        "list_characters" => list(shared),
        "read_character" => card_of(arguments).and_then(|card| read(shared, &card)),
        "propose_character" => propose(shared, arguments),
        _ => return None,
    };
    Some(ran)
}

fn card_of(arguments: &Value) -> Result<String, Refusal> {
    arguments
        .get("card")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| Refusal::from("`card` is missing"))
}

fn list(shared: &Shared) -> Result<Ran, Refusal> {
    let characters: Vec<Value> = shared
        .index()?
        .characters()?
        .into_iter()
        .map(|entry| json!({"card": entry.stem, "name": entry.name, "tags": entry.tags}))
        .collect();
    let shown = format!("Listed {} characters", characters.len());
    Ok(Ran::read(json!(characters), shown))
}

/// The fields of `card` the assistant knows, a missing one as empty.
fn fields_of(card: &Card) -> Map<String, Value> {
    let raw = card.to_value();
    let data = raw.get("data");
    FIELDS
        .iter()
        .map(|(key, list)| {
            let held = data.and_then(|data| data.get(*key));
            ((*key).to_owned(), normal(held, *list))
        })
        .collect()
}

/// `value` as the field holds it: a text, or a list of texts, empty when it
/// holds something else.
fn normal(value: Option<&Value>, list: bool) -> Value {
    if list {
        let texts: Vec<Value> = value
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter(|item| item.is_string())
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        Value::Array(texts)
    } else {
        Value::String(value.and_then(Value::as_str).unwrap_or_default().to_owned())
    }
}

/// The name on `card`, when there is such a card.
pub(super) fn name_of(shared: &Shared, card: &str) -> Option<String> {
    cards(shared).read(card).ok().map(|found| found.card.name)
}

fn read(shared: &Shared, card: &str) -> Result<Ran, Refusal> {
    let found = cards(shared).read(card)?;
    let fields = fields_of(&found.card);
    let shown = format!("Read {}", found.card.name);
    Ok(Ran::read(json!({"card": card, "fields": fields}), shown))
}

fn propose(shared: &Shared, arguments: &Value) -> Result<Ran, Refusal> {
    let summary = arguments
        .get("summary")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let given = arguments
        .get("fields")
        .and_then(Value::as_object)
        .ok_or_else(|| Refusal::from("`fields` is missing"))?;
    let card = arguments.get("card").and_then(Value::as_str);
    let (before, name) = match card {
        Some(card) => {
            let found = cards(shared).read(card)?;
            (fields_of(&found.card), found.card.name)
        }
        None => (Map::new(), String::new()),
    };
    let mut fields = Vec::new();
    for (key, after) in given {
        let list =
            listed(key).ok_or_else(|| Refusal(format!("no card field is called {key:?}")))?;
        if (list && !after.is_array()) || (!list && !after.is_string()) {
            let kind = if list { "a list of texts" } else { "a text" };
            return Err(Refusal(format!("{key} is {kind}")));
        }
        let after = normal(Some(after), list);
        let was = before
            .get(key)
            .cloned()
            .unwrap_or_else(|| normal(None, list));
        if after != was {
            fields.push(Field {
                key: key.clone(),
                before: was,
                after,
            });
        }
    }
    if fields.is_empty() {
        return Err(Refusal::from(
            "the proposal changes nothing: every field it gives holds that already",
        ));
    }
    let new = card.is_none();
    if new && !fields.iter().any(|field| field.key == "name") {
        return Err(Refusal::from("a new character needs a `name`"));
    }
    let title = if new {
        given
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    } else {
        name
    };
    let target = Target::Character {
        card: card.map(str::to_owned),
    };
    Ok(Ran::proposed(target, title, summary, fields))
}

/// Writes the chosen fields of a proposal for `card`, or makes a new
/// character of them. A field that no longer holds what the proposal saw
/// refuses the whole change.
pub(super) fn apply(
    shared: &Shared,
    card: Option<&str>,
    fields: &[Field],
) -> Result<Applied, Error> {
    let mut afters = Map::new();
    for field in fields {
        let list = listed(&field.key).ok_or_else(|| {
            Error::new(
                Code::BadRequest,
                format!("no card field is called {:?}", field.key),
            )
        })?;
        afters.insert(field.key.clone(), normal(Some(&field.after), list));
    }
    let store = cards(shared);
    let Some(card) = card else {
        let raw = json!({"spec": "chara_card_v2", "spec_version": "2.0", "data": afters});
        let made = store.create(&Card::from_value(&raw), None)?;
        return Ok(Applied { target: made.stem });
    };
    let mut found = store.read(card)?;
    let now = fields_of(&found.card);
    for field in fields {
        if now.get(&field.key) != Some(&field.before) {
            return Err(Error::new(
                Code::Conflict,
                format!(
                    "{} changed since the proposal: ask the assistant again",
                    field.key
                ),
            ));
        }
    }
    found.card = changed(&found.card, afters);
    store.edit(card, &found.card)?;
    Ok(Applied {
        target: card.to_owned(),
    })
}
