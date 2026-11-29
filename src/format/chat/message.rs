use serde_json::{Map, Value};

use crate::format::chat::attachment::Attachments;
use crate::format::chat::date::{self, SendDate, Timestamp};

/// Whether a value counts as true in JavaScript, which is how SillyTavern reads
/// the flags on a message and every other value a chat file holds.
#[must_use]
pub fn is_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64() != Some(0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// Who sent a message: the `name` a chat file holds, with `is_user` choosing the
/// variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Speaker<S> {
    /// The character, or the narrator.
    Character(S),
    /// The person at the keyboard.
    User(S),
}

impl<S> Speaker<S> {
    /// The name, whoever sent it.
    pub fn name(&self) -> &S {
        match self {
            Self::Character(name) | Self::User(name) => name,
        }
    }

    /// Whether the person at the keyboard sent it.
    #[must_use]
    pub fn is_user(&self) -> bool {
        matches!(self, Self::User(_))
    }
}

/// A message in a chat. Reads the keys `ChatMessage` names in
/// `public/global.d.ts`, and leaves every other key where it is.
#[derive(Debug, Clone, Copy)]
pub struct Message<'a>(&'a Map<String, Value>);

impl<'a> Message<'a> {
    pub(crate) fn new(fields: &'a Map<String, Value>) -> Self {
        Self(fields)
    }

    /// Who sent it. A message with no `name` reads as an empty name.
    #[must_use]
    pub fn speaker(&self) -> Speaker<&'a str> {
        let name = self
            .0
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if self.flag("is_user") {
            Speaker::User(name)
        } else {
            Speaker::Character(name)
        }
    }

    /// Whether SillyTavern leaves this message out of the prompt, which is the
    /// `is_system` flag its `coreChat` filters on in `public/script.js`.
    #[must_use]
    pub fn hidden(&self) -> bool {
        self.flag("is_system")
    }

    /// Whether it was sent under another character's name and picture, as the
    /// `/sendas` command sends one: `force_avatar`.
    #[must_use]
    pub fn force_avatar(&self) -> bool {
        self.flag("force_avatar")
    }

    /// The text shown for the message: `mes`.
    ///
    /// A chat that held a lone surrogate escape carries it in the private form
    /// [`crate::format::chat::parse`] gave it, which only [`crate::format::chat::render`] turns
    /// back into an escape. Rust has no `str` for a lone surrogate, so that form
    /// is what a reader sees.
    #[must_use]
    pub fn text(&self) -> &'a str {
        self.0
            .get("mes")
            .and_then(Value::as_str)
            .unwrap_or_default()
    }

    /// When it was sent, in whichever form the file holds.
    #[must_use]
    pub fn send_date(&self) -> Option<SendDate> {
        self.0.get("send_date").and_then(date::read)
    }

    /// How many swipes it holds. A message that was never swiped holds none.
    #[must_use]
    pub fn swipe_count(&self) -> usize {
        self.swipes().map_or(0, Vec::len)
    }

    /// The text of one swipe.
    #[must_use]
    pub fn swipe(&self, index: usize) -> Option<&'a str> {
        self.swipes()?.get(index)?.as_str()
    }

    /// Which swipe `mes` shows, clamped into range the way SillyTavern clamps
    /// `swipe_id` before it uses it.
    #[must_use]
    pub fn shown_swipe(&self) -> Option<usize> {
        let last = self.swipe_count().checked_sub(1)?;
        let shown = self.0.get("swipe_id").and_then(Value::as_i64).unwrap_or(0);
        Some(usize::try_from(shown).unwrap_or(0).min(last))
    }

    /// The card file of the character who spoke it, `original_avatar`, which
    /// a group chat sets on each character message so that it shows which
    /// member spoke.
    #[must_use]
    pub fn avatar(&self) -> Option<&'a str> {
        self.0.get("original_avatar").and_then(Value::as_str)
    }

    /// Whether the message shows a picture of its own, `force_avatar`, which
    /// a group chat and `/sendas` set, and which makes SillyTavern write the
    /// speaker's name into the prompt.
    #[must_use]
    pub fn forces_avatar(&self) -> bool {
        self.flag("force_avatar")
    }

    /// `extra`, the open bag of data SillyTavern hangs off a message.
    #[must_use]
    pub fn extra(&self) -> Option<&'a Map<String, Value>> {
        self.0.get("extra").and_then(Value::as_object)
    }

    /// The media and files the message carries.
    #[must_use]
    pub fn attachments(&self) -> Attachments {
        self.extra().map(Attachments::read).unwrap_or_default()
    }

    fn flag(&self, key: &str) -> bool {
        self.0.get(key).is_some_and(is_truthy)
    }

    fn swipes(&self) -> Option<&'a Vec<Value>> {
        self.0.get("swipes").and_then(Value::as_array)
    }
}

/// A message to append to a chat.
#[derive(Debug, Clone)]
pub struct NewMessage {
    /// Who sent it.
    pub speaker: Speaker<String>,
    /// Whether to keep it out of the prompt.
    pub hidden: bool,
    /// When it was sent. Written as the ISO string SillyTavern writes.
    pub sent_at: Timestamp,
    /// The text of the message.
    pub text: String,
    /// `extra`, empty unless the caller fills it.
    pub extra: Map<String, Value>,
    /// The card file of the group member who spoke it. Written as the
    /// `force_avatar` and `original_avatar` SillyTavern's `saveReply` sets in a
    /// group chat.
    pub avatar: Option<String>,
    /// Whether it carries SillyTavern's own picture, which its own messages
    /// and the narrator's both do.
    system: bool,
}

/// `systemUserName` of SillyTavern's `public/script.js`.
const SYSTEM_NAME: &str = "SillyTavern System";

/// `system_avatar` of the same file.
const SYSTEM_AVATAR: &str = "img/five.png";

/// `system_message_types.NARRATOR`, which `extra.type` of a narrator's
/// message carries.
const NARRATOR_TYPE: &str = "narrator";

impl NewMessage {
    /// A message that goes into the prompt and carries no `extra`.
    #[must_use]
    pub fn new(speaker: Speaker<String>, text: String, sent_at: Timestamp) -> Self {
        Self {
            speaker,
            hidden: false,
            sent_at,
            text,
            extra: Map::new(),
            avatar: None,
            system: false,
        }
    }

    /// A message SillyTavern sends under its own name, which stays out of the
    /// prompt.
    #[must_use]
    pub fn system(text: String, sent_at: Timestamp) -> Self {
        Self {
            hidden: true,
            system: true,
            ..Self::new(Speaker::Character(SYSTEM_NAME.to_owned()), text, sent_at)
        }
    }

    /// A message the narrator sends, which goes into the prompt under the
    /// narrator's name and SillyTavern's own picture, as `sendNarratorMessage`
    /// in `public/scripts/slash-commands.js` writes it.
    #[must_use]
    pub fn narrator(name: String, text: String, sent_at: Timestamp) -> Self {
        let mut message = Self {
            system: true,
            ..Self::new(Speaker::Character(name), text, sent_at)
        };
        message
            .extra
            .insert("type".to_owned(), Value::String(NARRATOR_TYPE.to_owned()));
        message
    }

    /// The keys in the order `sendMessageAsUser` and `getFirstMessage` write
    /// them in `public/script.js`.
    pub(crate) fn into_fields(self) -> Map<String, Value> {
        let is_user = self.speaker.is_user();
        let mut fields = Map::new();
        fields.insert(
            "name".to_owned(),
            Value::String(match self.speaker {
                Speaker::Character(name) | Speaker::User(name) => name,
            }),
        );
        fields.insert("is_user".to_owned(), Value::Bool(is_user));
        fields.insert("is_system".to_owned(), Value::Bool(self.hidden));
        fields.insert("send_date".to_owned(), Value::String(self.sent_at.to_iso()));
        fields.insert("mes".to_owned(), Value::String(self.text));
        fields.insert("extra".to_owned(), Value::Object(self.extra));
        if self.system {
            fields.insert(
                "force_avatar".to_owned(),
                Value::String(SYSTEM_AVATAR.to_owned()),
            );
        }
        if let Some(avatar) = self.avatar {
            fields.insert(
                "force_avatar".to_owned(),
                Value::String(thumbnail_url(&avatar)),
            );
            fields.insert("original_avatar".to_owned(), Value::String(avatar));
        }
        fields
    }
}

/// The URL SillyTavern's `getThumbnailUrl('avatar', file)` gives a card's
/// picture, which a group chat stores in `force_avatar`
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/script.js#L7548>).
#[must_use]
pub fn thumbnail_url(file: &str) -> String {
    thumbnail_of("avatar", file)
}

/// The same URL for a picture of another kind, which is `persona` for the
/// picture a persona carries.
#[must_use]
pub fn thumbnail_of(kind: &str, file: &str) -> String {
    format!("/thumbnail?type={kind}&file={}", encode_uri_component(file))
}

/// JavaScript's `encodeURIComponent`: every byte of the UTF-8 form but the
/// letters, digits and ``-_.!~*'()`` as `%XX`
/// (<https://tc39.es/ecma262/#sec-encodeuricomponent-uricomponent>).
fn encode_uri_component(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}
