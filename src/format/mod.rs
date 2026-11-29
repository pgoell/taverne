/// Character cards: in PNG files, JSON files, and CharX and BYAF archives.
pub mod card;
/// Chats stored as `.jsonl` files.
pub mod chat;
/// Chats from other programs, and from SillyTavern itself, turned into the
/// `.jsonl` SillyTavern's import writes.
pub mod import;
/// The lorebook file made of the lorebook a card embeds.
pub mod lorebook;

use serde_json::Value;

/// Whether JavaScript takes `value` for true.
pub(crate) fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().is_some_and(|found| found != 0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}
