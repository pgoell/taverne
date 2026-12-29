//! The characters, as the assistant reads them and proposes changes to them.

use serde_json::{Map, Value, json};

use super::super::change::{Applied, Field, Target};
use super::super::fields::{self, Kind, Spec};
use super::super::tools::{Ran, Refusal, tool};
use crate::api::error::Error;
use crate::api::routes::characters::cards::{cards, changed};
use crate::api::state::Shared;
use crate::format::card::Card;
use crate::prompt::injection::summary;
use crate::provider::backend::Tool;

const DEFAULT_CHAT_MESSAGES: usize = 30;
const MAX_CHAT_MESSAGES: usize = 80;
const MAX_MESSAGE_CHARS: usize = 2000;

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
            "list_chats",
            "Lists every chat of a character, with its message count and last message snippet.",
            json!({
                "type": "object",
                "properties": {"card": {"type": "string", "description": "The card id list_characters gives."}},
                "required": ["card"],
            }),
        ),
        tool(
            "read_chat",
            "Reads a character's chat: its running summary, author's note, total message count and recent messages.",
            json!({
                "type": "object",
                "properties": {
                    "card": {"type": "string", "description": "The card id."},
                    "chat": {"type": "string", "description": "The chat name list_chats gives."},
                    "limit": {"type": "integer", "description": "How many recent messages to include (default 30, max 80)."}
                },
                "required": ["card", "chat"],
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
        "list_chats" => super::text(arguments, "card").and_then(|card| list_chats(shared, &card)),
        "read_chat" => read_chat(shared, arguments),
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

fn list_chats(shared: &Shared, card: &str) -> Result<Ran, Refusal> {
    let chats: Vec<Value> = shared
        .index()?
        .chats(card)?
        .into_iter()
        .map(|info| {
            json!({
                "chat": info.file_id,
                "messages": info.chat_items,
                "last_message": clipped(&info.mes, 240),
            })
        })
        .collect();
    let shown = format!("Listed {} chats of {card}", chats.len());
    Ok(Ran::read(json!({"card": card, "chats": chats}), shown))
}

fn read_chat(shared: &Shared, arguments: &Value) -> Result<Ran, Refusal> {
    let card = super::text(arguments, "card")?;
    let chat = super::text(arguments, "chat")?;
    let limit = arguments
        .get("limit")
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .map(|n| n.clamp(1, MAX_CHAT_MESSAGES))
        .unwrap_or(DEFAULT_CHAT_MESSAGES);
    let held = shared
        .chats()
        .read(card.as_str(), &chat)
        .map_err(|error| Refusal(error.to_string()))?;
    let total = held.len();
    let start = total.saturating_sub(limit);
    let messages: Vec<Value> = held
        .messages()
        .enumerate()
        .skip(start)
        .filter(|(_, message)| !message.hidden())
        .map(|(index, message)| {
            json!({
                "index": index,
                "speaker": message.speaker().name(),
                "is_user": message.speaker().is_user(),
                "text": clipped(message.text(), MAX_MESSAGE_CHARS),
            })
        })
        .collect();
    let running_summary = summary::held(&held);
    let summary_text = (!running_summary.is_empty()).then_some(running_summary);
    let note = held
        .header()
        .and_then(|header| header.metadata())
        .and_then(|meta| meta.get("note_prompt"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let shown = format!("Read chat {chat} ({} messages)", messages.len());
    Ok(Ran::read(
        json!({
            "card": card,
            "chat": chat,
            "total": total,
            "summary": summary_text,
            "note": note,
            "messages": messages,
        }),
        shown,
    ))
}

fn clipped(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let kept: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{kept}…")
    } else {
        kept
    }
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

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};

    use serde_json::json;

    use super::*;
    use crate::store::data_dir::{DataDir, Kind};

    const CHAT: &str = concat!(
        r#"{"user_name":"User","character_name":"Mira","create_date":"2026-01-05@09h03m07s042ms","chat_metadata":{"note_prompt":"Keep tense."}}"#,
        "\n",
        r#"{"name":"Mira","is_user":false,"is_system":false,"send_date":"2026-01-05T09:03:07.042Z","mes":"First turn.","extra":{"memory":"They met at the dock."}}"#,
        "\n",
        r#"{"name":"User","is_user":true,"is_system":true,"send_date":"2026-01-05T09:04:00.000Z","mes":"Hidden.","extra":{}}"#,
        "\n",
        r#"{"name":"User","is_user":true,"is_system":false,"send_date":"2026-01-05T09:05:00.000Z","mes":"Visible reply.","extra":{}}"#,
    );

    #[test]
    fn lists_and_reads_chats_with_summary_and_note() {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("taverne-asst-chat-{}-{id}", std::process::id()));
        drop(fs::remove_dir_all(&root));
        fs::create_dir_all(&root).unwrap();
        let data = DataDir::open(&root).unwrap();
        let folder = data.file(Kind::Chats, &["Mira"]).unwrap();
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("Dock.jsonl"), CHAT).unwrap();

        let shared = Shared::new(data, "http://127.0.0.1:1/api/v1");
        let listed = run(&shared, "list_chats", &json!({"card": "Mira"}))
            .unwrap()
            .unwrap();
        assert_eq!(listed.result["chats"].as_array().unwrap().len(), 1);
        assert_eq!(listed.result["chats"][0]["chat"], "Dock");

        let read = run(
            &shared,
            "read_chat",
            &json!({"card": "Mira", "chat": "Dock"}),
        )
        .unwrap()
        .unwrap();
        assert_eq!(read.result["total"], 3);
        assert_eq!(read.result["summary"], "They met at the dock.");
        assert_eq!(read.result["note"], "Keep tense.");
        let messages = read.result["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0]["text"], "First turn.");
        assert_eq!(messages[1]["text"], "Visible reply.");

        drop(fs::remove_dir_all(&root));
    }
}
