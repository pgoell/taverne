use serde_json::{Map, Value};

use super::{Chat, Header, METADATA};
use crate::format::chat::message;

/// Rewrites that turn on who spoke each message: a character, or the user,
/// the system or the narrator.
impl Chat {
    /// Writes `name` as the character of this chat, as SillyTavern's
    /// `renamePastChats` writes it after a rename
    /// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/script.js#L7305>):
    /// the header's `character_name`, and the `name` of every message the
    /// character spoke. The user's messages, the hidden ones and the
    /// narrator's keep theirs. Returns `false` for a chat with no header line.
    #[must_use]
    pub fn rename_character(&mut self, name: &str) -> bool {
        let Some(header) = self.header.as_mut().and_then(Value::as_object_mut) else {
            return false;
        };
        header.insert("character_name".to_owned(), Value::String(name.to_owned()));
        for line in &mut self.messages {
            let Some(fields) = line.as_object_mut() else {
                continue;
            };
            if spoken_by_speaker(fields) && fields.contains_key("name") {
                fields.insert("name".to_owned(), Value::String(name.to_owned()));
            }
        }
        true
    }

    /// Writes `name` as the sender of the user's messages from `first` to
    /// `last`, and `avatar` as the picture they show, as SillyTavern's
    /// `syncUserNameToPersona` writes them
    /// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/personas.js#L1842>).
    /// A message whose sender is not `only`, when one is given, keeps its own.
    /// Returns how many messages were written.
    pub fn rename_sender(
        &mut self,
        range: impl Iterator<Item = usize>,
        name: &str,
        avatar: &str,
        only: Option<&str>,
    ) -> usize {
        let mut written = 0;
        for index in range {
            let Some(fields) = self.messages.get_mut(index).and_then(Value::as_object_mut) else {
                continue;
            };
            if !fields.get("is_user").is_some_and(message::is_truthy) {
                continue;
            }
            let sender = fields
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if only.is_some_and(|wanted| !sender.eq_ignore_ascii_case(wanted)) {
                continue;
            }
            fields.insert("name".to_owned(), Value::String(name.to_owned()));
            fields.insert("force_avatar".to_owned(), Value::String(avatar.to_owned()));
            written += 1;
        }
        written
    }

    /// The chat as SillyTavern's `convertSoloToGroupChat` turns a character's
    /// chat into a group chat
    /// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/bookmarks.js#L331>).
    /// The header keeps `chat_metadata` without `main_chat`, beside the
    /// `user_name` and `character_name` of `unused` a group chat carries. Each
    /// message the character spoke gets `name`, `original_avatar` and the
    /// `force_avatar` of the card file `avatar`, and an `extra.gen_id` of
    /// `first_gen_id` plus its place in the chat. A user message, a hidden one,
    /// the narrator's and one that already names a `force_avatar` stay as they
    /// are.
    #[must_use]
    pub fn to_group(&self, name: &str, avatar: &str, first_gen_id: i64) -> Self {
        let mut metadata = self
            .header()
            .and_then(Header::metadata)
            .cloned()
            .unwrap_or_default();
        metadata.shift_remove("main_chat");
        let mut header = Map::new();
        header.insert(METADATA.to_owned(), Value::Object(metadata));
        header.insert("user_name".to_owned(), Value::String("unused".to_owned()));
        header.insert(
            "character_name".to_owned(),
            Value::String("unused".to_owned()),
        );
        let mut messages = self.messages.clone();
        for (place, line) in (0_i64..).zip(&mut messages) {
            let Some(fields) = line.as_object_mut() else {
                continue;
            };
            if !spoken_by_character(fields) {
                continue;
            }
            if !matches!(
                fields.get("extra"),
                Some(Value::Object(_) | Value::Array(_))
            ) {
                fields.insert("extra".to_owned(), Value::Object(Map::new()));
            }
            fields.insert("name".to_owned(), Value::String(name.to_owned()));
            fields.insert(
                "original_avatar".to_owned(),
                Value::String(avatar.to_owned()),
            );
            fields.insert(
                "force_avatar".to_owned(),
                Value::String(message::thumbnail_url(avatar)),
            );
            if let Some(Value::Object(extra)) = fields.get_mut("extra") {
                extra.insert("gen_id".to_owned(), Value::from(first_gen_id + place));
            }
        }
        Self {
            header: Some(Value::Object(header)),
            messages,
        }
    }
}

/// Whether `convertSoloToGroupChat` hands the message to the group's one
/// member: not the user's, not a hidden one, not the narrator's, and not one
/// that already shows a picture of its own.
fn spoken_by_character(fields: &Map<String, Value>) -> bool {
    spoken_by_speaker(fields) && !fields.contains_key("force_avatar")
}

/// Whether the message is one a character spoke rather than the user, the
/// system or the narrator, which is what `renamePastChats` renames.
fn spoken_by_speaker(fields: &Map<String, Value>) -> bool {
    let flag = |key: &str| fields.get(key).is_some_and(message::is_truthy);
    let narrator = fields
        .get("extra")
        .and_then(|extra| extra.get("type"))
        .and_then(Value::as_str)
        == Some("narrator");
    !(flag("is_user") || flag("is_system") || narrator)
}
