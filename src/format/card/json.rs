use serde::Serialize;
use serde_json::ser::{PrettyFormatter, Serializer};
use serde_json::{Map, Value};

use super::{Card, CardError};

const PLACEHOLDER_NOTES: &str = "Creator's notes go here.";
const DEFAULT_TALKATIVENESS: f64 = 0.5;

/// Reads a JSON card file the way SillyTavern's `importFromJson` does
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/characters.js#L883>):
/// a card with a `spec` is a V2 or V3 card, taken whole but for what is the
/// user's own; one with a `name` is a V1 card and one with a `char_name` a
/// Pygmalion notepad export, both of which keep only the fields SillyTavern
/// copies out of them.
pub fn from_json(raw: &Value) -> Result<Card, CardError> {
    let fields = raw
        .as_object()
        .ok_or(CardError::Invalid("no JSON object"))?;
    if fields.contains_key("spec") {
        let mut card = Card::from_value(raw);
        card.extensions.fav = false;
        card.unknown.remove("chat");
        return Ok(card);
    }
    if fields.contains_key("name") {
        return Ok(old_card(fields, &V1));
    }
    if fields.contains_key("char_name") {
        return Ok(old_card(fields, &GRADIO));
    }
    Err(CardError::NoCard)
}

/// The card as SillyTavern's JSON export hands it out, without what is the
/// user's own, `JSON.stringify(card, null, 4)`.
pub fn to_json(card: &Card) -> String {
    let mut shared = card.clone();
    shared.extensions.fav = false;
    shared.unknown.remove("chat");
    let mut bytes = Vec::new();
    let mut out = Serializer::with_formatter(&mut bytes, PrettyFormatter::with_indent(b"    "));
    let written = shared.to_value().serialize(&mut out);
    debug_assert!(written.is_ok(), "a JSON value always serializes");
    String::from_utf8(bytes).unwrap_or_default()
}

/// Where an old card shape keeps the fields SillyTavern reads from it.
struct Shape {
    name: &'static str,
    description: &'static str,
    personality: Option<&'static str>,
    first_mes: &'static str,
    mes_example: &'static str,
    scenario: &'static str,
}

const V1: Shape = Shape {
    name: "name",
    description: "description",
    personality: Some("personality"),
    first_mes: "first_mes",
    mes_example: "mes_example",
    scenario: "scenario",
};

const GRADIO: Shape = Shape {
    name: "char_name",
    description: "char_persona",
    personality: None,
    first_mes: "char_greeting",
    mes_example: "example_dialogue",
    scenario: "world_scenario",
};

fn old_card(fields: &Map<String, Value>, shape: &Shape) -> Card {
    let field = |key: &str| text(fields.get(key));
    let notes = match fields
        .get("creatorcomment")
        .filter(|value| !value.is_null())
    {
        Some(comment) => text_of(comment),
        None => text(fields.get("creator_notes")).replacen(PLACEHOLDER_NOTES, "", 1),
    };
    let mut card = Card {
        name: field(shape.name),
        description: field(shape.description),
        personality: shape.personality.map(field).unwrap_or_default(),
        first_mes: field(shape.first_mes),
        mes_example: field(shape.mes_example),
        scenario: field(shape.scenario),
        creator_notes: notes.clone(),
        creator: field("creator"),
        tags: tags(fields.get("tags")),
        ..Card::default()
    };
    card.extensions.talkativeness = talkativeness(fields.get("talkativeness"));
    card.unknown
        .insert("creatorcomment".to_owned(), notes.into());
    card
}

fn text(value: Option<&Value>) -> String {
    value.map(text_of).unwrap_or_default()
}

fn text_of(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null | Value::Bool(false) => String::new(),
        other => other.to_string(),
    }
}

/// A V1 card's tags, which SillyTavern's `charaFormatData` takes as a list or
/// as one text of tags between commas.
fn tags(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::String(listed)) => listed
            .split(',')
            .map(str::trim)
            .filter(|tag| !tag.is_empty())
            .map(str::to_owned)
            .collect(),
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        _ => Vec::new(),
    }
}

/// `talkativeness || 0.5`, as `charaFormatData` reads it: no number, or zero,
/// is the default.
fn talkativeness(value: Option<&Value>) -> f64 {
    let number = match value {
        Some(Value::Number(number)) => number.as_f64(),
        Some(Value::String(text)) => text.trim().parse().ok(),
        _ => None,
    };
    number
        .filter(|found| *found != 0.0 && !found.is_nan())
        .unwrap_or(DEFAULT_TALKATIVENESS)
}
