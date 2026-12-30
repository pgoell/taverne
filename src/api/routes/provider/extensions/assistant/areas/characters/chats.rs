//! Reading character chats and group chats for the assistant, with
//! running summaries, author's notes, bound lorebooks, and pagination.

use serde_json::{Value, json};

use super::super::super::tools::{Ran, Refusal, tool};
use crate::api::state::Shared;
use crate::prompt::injection::summary;
use crate::provider::backend::Tool;
use crate::store::chats::{Folder, Groups};

const DEFAULT_CHAT_MESSAGES: usize = 30;
const MAX_CHAT_MESSAGES: usize = 80;
const MAX_MESSAGE_CHARS: usize = 2000;

pub(super) fn tools() -> Vec<Tool> {
    vec![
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
            "Reads a character's chat: running summary, author's note, bound lorebook, persona, total message count and visible messages. Use `before` to page earlier and `full: true` to avoid clipping long messages.",
            json!({
                "type": "object",
                "properties": {
                    "card": {"type": "string", "description": "The card id."},
                    "chat": {"type": "string", "description": "The chat name list_chats gives."},
                    "limit": {"type": "integer", "description": "How many visible messages to include (default 30, max 80)."},
                    "before": {"type": "integer", "description": "Only return messages with index strictly less than this, for reading earlier history."},
                    "full": {"type": "boolean", "description": "When true (or when limit is 1), return full unclipped message text."}
                },
                "required": ["card", "chat"],
            }),
        ),
        tool(
            "list_groups",
            "Lists every group chat group: its id, name, member card ids and chat names.",
            json!({"type": "object", "properties": {}}),
        ),
        tool(
            "read_group_chat",
            "Reads a group's chat: running summary, author's note, bound lorebook, total message count and visible messages.",
            json!({
                "type": "object",
                "properties": {
                    "group": {"type": "string", "description": "The group id list_groups gives."},
                    "chat": {"type": "string", "description": "The group chat name."},
                    "limit": {"type": "integer", "description": "How many visible messages to include (default 30, max 80)."},
                    "before": {"type": "integer", "description": "Only return messages with index strictly less than this."},
                    "full": {"type": "boolean", "description": "When true (or when limit is 1), return full unclipped message text."}
                },
                "required": ["group", "chat"],
            }),
        ),
    ]
}

/// The name and member stems of `group`, when there is such a group.
pub(in super::super::super) fn group_context(
    shared: &Shared,
    id: &str,
) -> Option<(String, Vec<String>)> {
    Groups::new(shared.data().clone())
        .get(id)
        .ok()
        .map(|group| {
            let members = group
                .members()
                .into_iter()
                .map(|file| file.strip_suffix(".png").unwrap_or(file).to_owned())
                .collect();
            (group.name().to_owned(), members)
        })
}

/// The lorebook bound to a chat's `chat_metadata.world`, if any.
pub(in super::super::super) fn chat_world(
    shared: &Shared,
    folder: Folder<'_>,
    chat: &str,
) -> Option<String> {
    let held = shared.chats().read(folder, chat).ok()?;
    held.header()
        .and_then(|header| header.metadata())
        .and_then(|meta| meta.get("world"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
}

pub(super) fn list_chats(shared: &Shared, card: &str) -> Result<Ran, Refusal> {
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

pub(super) fn list_groups(shared: &Shared) -> Result<Ran, Refusal> {
    let groups: Vec<Value> = Groups::new(shared.data().clone())
        .list()
        .map_err(|error| Refusal(error.to_string()))?
        .into_iter()
        .map(|group| {
            let members: Vec<&str> = group
                .members()
                .into_iter()
                .map(|file| file.strip_suffix(".png").unwrap_or(file))
                .collect();
            json!({
                "group": group.id(),
                "name": group.name(),
                "members": members,
                "chats": group.chats(),
            })
        })
        .collect();
    let shown = format!("Listed {} groups", groups.len());
    Ok(Ran::read(json!(groups), shown))
}

pub(super) fn read_chat(shared: &Shared, arguments: &Value) -> Result<Ran, Refusal> {
    let card = super::super::text(arguments, "card")?;
    let chat = super::super::text(arguments, "chat")?;
    let mut payload = read_chat_from(shared, Folder::Card(&card), &chat, arguments)?;
    payload["card"] = json!(card);
    let count = payload["messages"].as_array().map_or(0, Vec::len);
    Ok(Ran::read(
        payload,
        format!("Read chat {chat} ({count} messages)"),
    ))
}

pub(super) fn read_group_chat(shared: &Shared, arguments: &Value) -> Result<Ran, Refusal> {
    let group_id = super::super::text(arguments, "group")?;
    let chat = super::super::text(arguments, "chat")?;
    let group = Groups::new(shared.data().clone())
        .get(&group_id)
        .map_err(|error| Refusal(error.to_string()))?;
    if !group.chats().contains(&chat.as_str()) {
        return Err(Refusal(format!("group {group_id:?} has no chat {chat:?}")));
    }
    let mut payload = read_chat_from(shared, Folder::Group, &chat, arguments)?;
    payload["group"] = json!(group_id);
    payload["group_name"] = json!(group.name());
    let count = payload["messages"].as_array().map_or(0, Vec::len);
    Ok(Ran::read(
        payload,
        format!("Read group chat {chat} ({count} messages)"),
    ))
}

fn read_chat_from(
    shared: &Shared,
    folder: Folder<'_>,
    chat: &str,
    arguments: &Value,
) -> Result<Value, Refusal> {
    let limit = arguments
        .get("limit")
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .map(|n| n.clamp(1, MAX_CHAT_MESSAGES))
        .unwrap_or(DEFAULT_CHAT_MESSAGES);
    let before = arguments
        .get("before")
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok());
    let full = arguments
        .get("full")
        .and_then(Value::as_bool)
        .unwrap_or(limit == 1);
    let held = shared
        .chats()
        .read(folder, chat)
        .map_err(|error| Refusal(error.to_string()))?;
    let total = held.len();
    let visible: Vec<_> = held
        .messages()
        .enumerate()
        .filter(|(index, message)| !message.hidden() && before.is_none_or(|b| *index < b))
        .collect();
    let start = visible.len().saturating_sub(limit);
    let has_more = start > 0;
    let slice = &visible[start..];
    let oldest_index = slice.first().map(|(index, _)| *index);
    let messages: Vec<Value> = slice
        .iter()
        .map(|(index, message)| {
            let text = if full {
                message.text().to_owned()
            } else {
                clipped(message.text(), MAX_MESSAGE_CHARS)
            };
            json!({
                "index": index,
                "speaker": message.speaker().name(),
                "is_user": message.speaker().is_user(),
                "text": text,
            })
        })
        .collect();
    let running_summary = summary::held(&held);
    let summary_text = (!running_summary.is_empty()).then_some(running_summary);
    let meta = held.header().and_then(|header| header.metadata());
    let meta_str = |key: &str| {
        meta.and_then(|meta| meta.get(key))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    Ok(json!({
        "chat": chat,
        "total": total,
        "has_more": has_more,
        "oldest_index": oldest_index,
        "summary": summary_text,
        "note": meta_str("note_prompt"),
        "chat_world": meta_str("world"),
        "persona": meta_str("persona"),
        "messages": messages,
    }))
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

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};

    use serde_json::json;

    use super::super::run;
    use crate::api::state::Shared;
    use crate::store::data_dir::{DataDir, Kind};

    const CHAT: &str = concat!(
        r#"{"user_name":"User","character_name":"Mira","create_date":"2026-01-05@09h03m07s042ms","chat_metadata":{"note_prompt":"Keep tense.","world":"Harbour"}}"#,
        "\n",
        r#"{"name":"Mira","is_user":false,"is_system":false,"send_date":"2026-01-05T09:03:07.042Z","mes":"First turn.","extra":{"memory":"They met at the dock."}}"#,
        "\n",
        r#"{"name":"User","is_user":true,"is_system":true,"send_date":"2026-01-05T09:04:00.000Z","mes":"Hidden.","extra":{}}"#,
        "\n",
        r#"{"name":"User","is_user":true,"is_system":false,"send_date":"2026-01-05T09:05:00.000Z","mes":"Visible reply.","extra":{}}"#,
    );

    #[test]
    fn lists_and_reads_chats_with_summary_note_and_pagination() {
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
            &json!({"card": "Mira", "chat": "Dock", "limit": 2}),
        )
        .unwrap()
        .unwrap();
        assert_eq!(read.result["total"], 3);
        assert_eq!(read.result["summary"], "They met at the dock.");
        assert_eq!(read.result["note"], "Keep tense.");
        assert_eq!(read.result["chat_world"], "Harbour");
        assert_eq!(read.result["has_more"], false);
        let messages = read.result["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0]["text"], "First turn.");
        assert_eq!(messages[1]["text"], "Visible reply.");

        let page = run(
            &shared,
            "read_chat",
            &json!({"card": "Mira", "chat": "Dock", "limit": 1}),
        )
        .unwrap()
        .unwrap();
        assert_eq!(page.result["has_more"], true);
        assert_eq!(page.result["oldest_index"], 2);
        let earlier = run(
            &shared,
            "read_chat",
            &json!({"card": "Mira", "chat": "Dock", "before": 2, "limit": 1}),
        )
        .unwrap()
        .unwrap();
        assert_eq!(earlier.result["messages"][0]["text"], "First turn.");

        drop(fs::remove_dir_all(&root));
    }
}
