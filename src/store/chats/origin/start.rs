use jiff::tz::TimeZone;
use serde_json::{Map, Value, json};

use crate::format::card::Card;
use crate::format::chat::{Chat, Timestamp};
use crate::store::chats::{ChatError, Chats, Folder, Revision};
use crate::store::settings::secrets;

/// What a new chat starts from.
#[derive(Clone, Copy, Debug)]
pub struct Start<'a> {
    /// The card the chat is with.
    pub card: &'a Card,
    /// The name the user writes as, which the header keeps as `user_name`.
    pub user: &'a str,
    /// Which of [`greetings`] opens the chat.
    pub greeting: usize,
    pub now: Timestamp,
}

/// The greetings a chat with `card` can open on, in the order SillyTavern's
/// `getFirstMessage` puts them into the first message's swipes: the first
/// message, then the alternate greetings, with an empty first message left
/// out (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/script.js>).
#[must_use]
pub fn greetings(card: &Card) -> Vec<&str> {
    let mut found: Vec<&str> = std::iter::once(card.first_mes.as_str())
        .chain(card.alternate_greetings.iter().map(String::as_str))
        .collect();
    if found.len() > 1 && found[0].is_empty() {
        found.remove(0);
    }
    found
}

/// `when` in local time as SillyTavern's `humanizedDateTime` writes it, which
/// names a new chat and fills its `create_date`: `2026-11-29@10h15m03s`.
#[must_use]
pub fn humanized(when: Timestamp) -> String {
    let local = jiff::Timestamp::from_millisecond(when.unix_millis())
        .unwrap_or_default()
        .to_zoned_datetime(TimeZone::system());
    format!(
        "{:04}-{:02}-{:02}@{:02}h{:02}m{:02}s",
        local.year(),
        local.month(),
        local.day(),
        local.hour(),
        local.minute(),
        local.second(),
    )
}

impl Start<'_> {
    /// The new chat: the header SillyTavern's `saveChat` writes, and the
    /// greeting as `getFirstMessage` builds it, with its macros, which the
    /// caller resolves as the chat is first shown. A card with no greeting at
    /// all opens on no message. Fails with [`ChatError::NoGreeting`] when the
    /// card has no such greeting.
    pub fn chat(self) -> Result<Chat, ChatError> {
        Ok(Chat::from_lines(lines(self)?))
    }
}

fn lines(start: Start<'_>) -> Result<Vec<Value>, ChatError> {
    let header = json!({
        "user_name": start.user,
        "character_name": start.card.chat_name(),
        "create_date": humanized(start.now),
        "chat_metadata": {"integrity": secrets::id()},
    });
    let found = greetings(start.card);
    let Some(text) = found.get(start.greeting) else {
        return Err(ChatError::NoGreeting(start.greeting));
    };
    if found.len() == 1 && text.is_empty() {
        return Ok(vec![header]);
    }
    let mut message = Map::new();
    message.insert("name".to_owned(), start.card.chat_name().into());
    message.insert("is_user".to_owned(), false.into());
    message.insert("is_system".to_owned(), false.into());
    message.insert("send_date".to_owned(), start.now.to_iso().into());
    message.insert("mes".to_owned(), (*text).into());
    message.insert("extra".to_owned(), Value::Object(Map::new()));
    if found.len() > 1 {
        message.insert("swipe_id".to_owned(), start.greeting.into());
        message.insert("swipes".to_owned(), found.into());
        message.insert("swipe_info".to_owned(), Value::Array(Vec::new()));
    }
    Ok(vec![header, Value::Object(message)])
}

impl Chats {
    /// Writes `fresh`, which [`Start::chat`] makes, as the new chat
    /// `chats/<card>/<chat>.jsonl`, and answers the name the file ended up
    /// with, which is `chat` once it is safe to put in a path, and its
    /// revision. Fails with [`ChatError::Taken`] when the character has a chat
    /// of that name.
    pub fn create(
        &self,
        card: &str,
        chat: &str,
        fresh: &Chat,
    ) -> Result<(String, Revision), ChatError> {
        let body = fresh.render();
        let _writing = self.writing();
        self.put_new(Folder::Card(card), chat, &body)
    }
}
