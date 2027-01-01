//! The characters and groups, as the assistant reads them and proposes
//! character card changes.

mod chats;

use serde_json::{Map, Value, json};

pub(in super::super) use self::chats::{chat_world, group_context};
use super::super::change::{Applied, Field, Target};
use super::super::fields::{self, Spec, text, texts};
use super::super::tools::{Ran, Refusal, tool};
use crate::api::error::Error;
use crate::api::routes::characters::cards::{cards, changed};
use crate::api::state::Shared;
use crate::format::card::Card;
use crate::provider::backend::Tool;
use crate::store::worlds;

/// The fields of a V2 card's `data` the assistant reads and writes, plus
/// `world` (stored at `data.extensions.world`).
const SPEC: Spec = &[
    text("name").description("The character's display name."),
    text("description").description("Main character definition read by the model."),
    text("personality").description("Short temperament summary."),
    text("scenario").description("Opening situation of the chat."),
    text("first_mes").description("First message sent by {{char}}."),
    text("mes_example").description("Dialogue examples starting with <START> blocks."),
    texts("alternate_greetings").description("Full list of alternate opening messages."),
    texts("tags").description("Full list of short lowercase genre/theme tags."),
    text("world").description("Name of the linked lorebook (extensions.world), empty for none."),
    text("creator_notes").description("Notes for humans, never sent to the model."),
    text("system_prompt").description("Card-level system prompt override."),
    text("post_history_instructions").description("Card-level post-history instructions."),
    text("creator").description("Card author name."),
    text("character_version").description("Card version label."),
];

/// The tools this area offers.
pub(in super::super) fn tools() -> Vec<Tool> {
    let mut offered = vec![
        tool(
            "list_characters",
            "Lists every character: its card id, its name and its tags.",
            json!({"type": "object", "properties": {}}),
        ),
        tool(
            "read_character",
            "Reads one character's card: every editable field (including linked lorebook `world`), whether it embeds a character_book, and active global lorebooks.",
            json!({
                "type": "object",
                "properties": {"card": {"type": "string", "description": "The card id list_characters gives."}},
                "required": ["card"],
            }),
        ),
    ];
    offered.extend(chats::tools());
    offered.push(tool(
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
    ));
    offered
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
        "list_chats" => {
            super::text(arguments, "card").and_then(|card| chats::list_chats(shared, &card))
        }
        "read_chat" => chats::read_chat(shared, arguments),
        "list_groups" => chats::list_groups(shared),
        "read_group_chat" => chats::read_group_chat(shared, arguments),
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

/// The fields of `card`'s `data` the assistant knows, with `extensions.world`
/// surfaced as `world`.
fn data_of(card: &Card) -> Map<String, Value> {
    let raw = card.to_value();
    let mut data = raw
        .get("data")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    data.insert("world".to_owned(), json!(card.extensions.world));
    fields::view(SPEC, &data)
}

/// The name and linked lorebook of `card`, when there is such a card.
pub(in super::super) fn card_context(shared: &Shared, card: &str) -> Option<(String, String)> {
    cards(shared)
        .read(card)
        .ok()
        .map(|found| (found.card.name, found.card.extensions.world))
}

fn read(shared: &Shared, card: &str) -> Result<Ran, Refusal> {
    let found = cards(shared).read(card)?;
    let global_lorebooks = shared
        .settings()
        .map(|settings| worlds::global(&settings))
        .unwrap_or_default();
    let shown = format!("Read {}", found.card.name);
    Ok(Ran::read(
        json!({
            "card": card,
            "fields": data_of(&found.card),
            "has_embedded_lorebook": found.card.character_book.is_some(),
            "global_lorebooks": global_lorebooks,
        }),
        shown,
    ))
}

fn propose(shared: &Shared, arguments: &Value) -> Result<Ran, Refusal> {
    let (summary, given) = super::proposal_of(arguments)?;
    let card = super::opt_text(arguments, "card");
    let held = match &card {
        Some(card) => Some(cards(shared).read(card)?),
        None => None,
    };
    if let Some(name) = given.get("name").and_then(Value::as_str)
        && name.trim().is_empty()
    {
        return Err(Refusal::from("a character's `name` cannot be empty"));
    }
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
    let target = Target::Character { card };
    Ok(Ran::proposed(target, title, summary, fields))
}

fn put_world(afters: &mut Map<String, Value>) -> Option<String> {
    afters
        .remove("world")
        .and_then(|value| value.as_str().map(str::to_owned))
}

/// Writes the chosen fields to `card`, or makes a new character of them.
pub(in super::super) fn apply(
    shared: &Shared,
    card: Option<&str>,
    fields: &[Field],
) -> Result<Applied, Error> {
    let store = cards(shared);
    let Some(card) = card else {
        let mut data = fields::chosen(SPEC, None, fields)?;
        super::require_text(&data, "name", true, "a new character needs a `name`")?;
        let world = put_world(&mut data);
        let raw = json!({"spec": "chara_card_v2", "spec_version": "2.0", "data": data});
        let mut fresh = Card::from_value(&raw);
        if let Some(world) = world {
            fresh.extensions.world = world;
        }
        let made = store.create(&fresh, None)?;
        return Ok(Applied { target: made.stem });
    };
    store.try_change::<Error>(card, |held| {
        let mut afters = fields::chosen(SPEC, Some(&data_of(held)), fields)?;
        super::require_text(
            &afters,
            "name",
            false,
            "a character's `name` cannot be empty",
        )?;
        let world = put_world(&mut afters);
        *held = changed(held, afters);
        if let Some(world) = world {
            held.extensions.world = world;
        }
        Ok(())
    })?;
    Ok(Applied {
        target: card.to_owned(),
    })
}
