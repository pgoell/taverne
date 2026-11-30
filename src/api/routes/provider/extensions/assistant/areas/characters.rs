//! The characters, as the assistant reads them and proposes changes to them.

use serde_json::{Map, Value, json};

use super::super::change::{Applied, Field, Target};
use super::super::fields::{self, Kind, Spec};
use super::super::tools::{Ran, Refusal, tool};
use crate::api::error::Error;
use crate::api::routes::characters::cards::{cards, changed};
use crate::api::state::Shared;
use crate::format::card::Card;
use crate::provider::backend::Tool;

/// The fields of a V2 card's `data` the assistant reads and writes.
const SPEC: Spec = &[
    ("name", Kind::Text),
    ("description", Kind::Text),
    ("personality", Kind::Text),
    ("scenario", Kind::Text),
    ("first_mes", Kind::Text),
    ("mes_example", Kind::Text),
    ("alternate_greetings", Kind::Texts),
    ("tags", Kind::Texts),
    ("creator_notes", Kind::Text),
    ("system_prompt", Kind::Text),
    ("post_history_instructions", Kind::Text),
    ("creator", Kind::Text),
    ("character_version", Kind::Text),
];

/// The tools this area offers.
pub(in super::super) fn tools() -> Vec<Tool> {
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
                    "fields": fields::properties(SPEC),
                },
                "required": ["summary", "fields"],
            }),
        ),
    ]
}

/// Runs `name` when it is one of this area's tools.
pub(in super::super) fn run(
    shared: &Shared,
    name: &str,
    arguments: &Value,
) -> Option<Result<Ran, Refusal>> {
    let ran = match name {
        "list_characters" => list(shared),
        "read_character" => super::text(arguments, "card").and_then(|card| read(shared, &card)),
        "propose_character" => propose(shared, arguments),
        _ => return None,
    };
    Some(ran)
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

/// The fields of `card`'s `data` the assistant knows.
fn data_of(card: &Card) -> Map<String, Value> {
    let raw = card.to_value();
    let data = raw
        .get("data")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    fields::view(SPEC, &data)
}

/// The name on `card`, when there is such a card.
pub(in super::super) fn name_of(shared: &Shared, card: &str) -> Option<String> {
    cards(shared).read(card).ok().map(|found| found.card.name)
}

fn read(shared: &Shared, card: &str) -> Result<Ran, Refusal> {
    let found = cards(shared).read(card)?;
    let shown = format!("Read {}", found.card.name);
    Ok(Ran::read(
        json!({"card": card, "fields": data_of(&found.card)}),
        shown,
    ))
}

fn propose(shared: &Shared, arguments: &Value) -> Result<Ran, Refusal> {
    let (summary, given) = super::proposal_of(arguments)?;
    let card = arguments.get("card").and_then(Value::as_str);
    let held = match card {
        Some(card) => Some(cards(shared).read(card)?),
        None => None,
    };
    let data = held.as_ref().map(|found| data_of(&found.card));
    let fields = fields::proposed(SPEC, data.as_ref(), given)?;
    let title = match &held {
        Some(found) => found.card.name.clone(),
        None => {
            if !fields.iter().any(|field| field.key == "name") {
                return Err(Refusal::from("a new character needs a `name`"));
            }
            given
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        }
    };
    let target = Target::Character {
        card: card.map(str::to_owned),
    };
    Ok(Ran::proposed(target, title, summary, fields))
}

/// Writes the chosen fields to `card`, or makes a new character of them.
pub(in super::super) fn apply(
    shared: &Shared,
    card: Option<&str>,
    fields: &[Field],
) -> Result<Applied, Error> {
    let store = cards(shared);
    let Some(card) = card else {
        let data = fields::chosen(SPEC, None, fields)?;
        let raw = json!({"spec": "chara_card_v2", "spec_version": "2.0", "data": data});
        let made = store.create(&Card::from_value(&raw), None)?;
        return Ok(Applied { target: made.stem });
    };
    let mut found = store.read(card)?;
    let afters = fields::chosen(SPEC, Some(&data_of(&found.card)), fields)?;
    found.card = changed(&found.card, afters);
    store.edit(card, &found.card)?;
    Ok(Applied {
        target: card.to_owned(),
    })
}
