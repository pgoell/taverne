use std::borrow::Cow;
use std::fmt::Write as _;

use serde_json::{Map, Value};

use crate::format::chat::date::Timestamp;
use crate::format::chat::escape;
use crate::format::chat::message::{self, Message, NewMessage};
use crate::format::chat::swipe;

mod speakers;

/// Reads a `.jsonl` chat: the header line, then one message per line. As in
/// SillyTavern, a line that is not JSON, or is an empty value, is dropped. A
/// lone surrogate escape is kept, and [`render`] writes it back:
///
/// ```
/// let stored = r#"{"mes":"\ud83d"}"#;
/// assert_eq!(taverne::format::chat::render(&taverne::format::chat::parse(stored)), stored);
/// ```
pub fn parse(text: &str) -> Vec<Value> {
    text.split('\n')
        .filter_map(|line| serde_json::from_str(&escape::mark(line)).ok())
        .filter(message::is_truthy)
        .collect()
}

/// Writes a chat as SillyTavern stores it: one line each, no trailing newline.
pub fn render(lines: &[Value]) -> String {
    join(lines.iter())
}

/// The one writer: every chat leaves through here, so the escapes
/// [`parse`] marked are written back as SillyTavern wrote them.
fn join<'a>(lines: impl Iterator<Item = &'a Value>) -> String {
    let mut out = String::new();
    for (at, line) in lines.enumerate() {
        if at > 0 {
            out.push('\n');
        }
        let start = out.len();
        let _infallible = write!(out, "{line}");
        let unmarked = match escape::unmark(&out[start..]) {
            Cow::Owned(unmarked) => Some(unmarked),
            Cow::Borrowed(_) => None,
        };
        if let Some(unmarked) = unmarked {
            out.truncate(start);
            out.push_str(&unmarked);
        }
    }
    out
}

const METADATA: &str = "chat_metadata";

/// A chat file's first line, which holds `chat_metadata` and the keys
/// SillyTavern keeps only so that older files still load. Follows `ChatHeader`
/// in `public/global.d.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header<'a>(&'a Map<String, Value>);

impl<'a> Header<'a> {
    /// Every key of the line, as the file holds them.
    #[must_use]
    pub fn fields(self) -> &'a Map<String, Value> {
        self.0
    }

    /// `chat_metadata`, the chat's own open bag of data.
    #[must_use]
    pub fn metadata(self) -> Option<&'a Map<String, Value>> {
        self.0.get(METADATA).and_then(Value::as_object)
    }

    /// `chat_metadata.variables`, the variables this chat keeps, which the
    /// `{{setvar}}` family of macros reads and writes.
    #[must_use]
    pub fn variables(self) -> Option<&'a Map<String, Value>> {
        self.metadata()?.get("variables").and_then(Value::as_object)
    }
}

/// A chat forked from one message of another, which [`Chat::link`] records on
/// that message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link<'a> {
    /// A copy SillyTavern opens at once, named `<chat> - Branch #<n>`.
    Branch(&'a str),
    /// A named copy SillyTavern stays out of, one per message.
    Checkpoint(&'a str),
}

/// A chat: the header line, then the messages, as SillyTavern's `ChatFile`
/// holds them in `public/global.d.ts`.
///
/// Every key a line holds stays where it is, so a chat that was read and not
/// changed renders back byte for byte.
#[derive(Debug, Clone, Default)]
pub struct Chat {
    header: Option<Value>,
    messages: Vec<Value>,
}

impl Chat {
    /// Reads a chat file. The first line is the header, as `getChatResult` in
    /// `public/script.js` takes it.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        Self::from_lines(parse(text))
    }

    /// Reads a chat file strictly for mutation, returning `None` if any line is
    /// empty, unreadable JSON, or falsy, or if the first line is not a JSON
    /// object. Allows an empty file or a single trailing newline.
    #[must_use]
    pub fn parse_strict(text: &str) -> Option<Self> {
        if text.is_empty() {
            return Some(Self::default());
        }
        let body = text.strip_suffix('\n').unwrap_or(text);
        let mut lines = Vec::new();
        for line in body.split('\n') {
            let value: Value = serde_json::from_str(&escape::mark(line)).ok()?;
            if !message::is_truthy(&value) {
                return None;
            }
            lines.push(value);
        }
        if !lines.first().is_some_and(Value::is_object) {
            return None;
        }
        Some(Self::from_lines(lines))
    }

    /// A chat of `lines` as a file holds them: the header first, then the
    /// messages.
    #[must_use]
    pub fn from_lines(lines: Vec<Value>) -> Self {
        let mut lines = lines.into_iter();
        Self {
            header: lines.next(),
            messages: lines.collect(),
        }
    }

    /// Writes the chat back out.
    #[must_use]
    pub fn render(&self) -> String {
        join(self.header.iter().chain(&self.messages))
    }

    /// The header, when the file has one.
    #[must_use]
    pub fn header(&self) -> Option<Header<'_>> {
        self.header.as_ref().and_then(Value::as_object).map(Header)
    }

    /// Puts `value` in the header's `chat_metadata` under `key`, or takes the
    /// key out when `value` is `None`, which is how SillyTavern holds what one
    /// chat alone is set up with. Every other key keeps its value and its
    /// place, and the messages are untouched. Answers `false` when the file
    /// holds no header line, which SillyTavern always writes.
    #[must_use]
    pub fn set_metadata(&mut self, key: &str, value: Option<Value>) -> bool {
        let Some(fields) = self.header.as_mut().and_then(Value::as_object_mut) else {
            return false;
        };
        let found = fields
            .entry(METADATA)
            .or_insert_with(|| Value::Object(Map::new()));
        if !found.is_object() {
            *found = Value::Object(Map::new());
        }
        let Value::Object(metadata) = found else {
            return false;
        };
        match value {
            Some(value) => metadata.insert(key.to_owned(), value),
            None => metadata.shift_remove(key),
        };
        true
    }

    /// How many messages the chat holds, not counting the header.
    #[must_use]
    pub fn len(&self) -> usize {
        self.messages.len()
    }

    /// Whether the chat holds no messages.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.messages.is_empty()
    }

    /// One message.
    #[must_use]
    pub fn message(&self, index: usize) -> Option<Message<'_>> {
        self.messages.get(index)?.as_object().map(Message::new)
    }

    /// The message lines as the file holds them, every key in its place, with
    /// the indices [`Chat::message`] takes.
    #[must_use]
    pub fn lines(&self) -> &[Value] {
        &self.messages
    }

    /// The messages in order, skipping any line that is not a JSON object,
    /// which SillyTavern would not have written. Indices from this iterator can
    /// differ from the ones [`Chat::message`] takes.
    pub fn messages(&self) -> impl Iterator<Item = Message<'_>> {
        self.messages
            .iter()
            .filter_map(Value::as_object)
            .map(Message::new)
    }

    /// Appends a message and returns its index. A chat with no header gets
    /// none: the caller writes that line.
    pub fn append(&mut self, message: NewMessage) -> usize {
        self.messages.push(Value::Object(message.into_fields()));
        self.messages.len() - 1
    }

    /// Puts a message written out key by key at `at`, moving the messages from
    /// there on down, or at the end when `at` is `None` or past the last
    /// message, which is how the commands that take an `at=` insert one
    /// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/slash-commands.js#L6001>).
    /// Returns its index.
    pub fn insert(&mut self, at: Option<usize>, fields: Map<String, Value>) -> usize {
        let index = at
            .filter(|&at| at <= self.messages.len())
            .unwrap_or(self.messages.len());
        self.messages.insert(index, Value::Object(fields));
        index
    }

    /// Puts `value` on a message under `key`, or takes the key out when there
    /// is no value, leaving every other key in its place. Returns `false` when
    /// there is no such message.
    #[must_use]
    pub fn set_field(&mut self, index: usize, key: &str, value: Option<Value>) -> bool {
        let Some(fields) = self.fields_mut(index) else {
            return false;
        };
        match value {
            Some(value) => fields.insert(key.to_owned(), value),
            None => fields.shift_remove(key),
        };
        true
    }

    /// Takes one swipe out of a message and returns the swipe it shows
    /// afterwards, the text of which becomes the message's own. Without a
    /// swipe the one on show goes. Returns `None` for a message that holds no
    /// swipes, holds only one, or has no such swipe, each of which SillyTavern
    /// refuses as well.
    pub fn delete_swipe(&mut self, index: usize, swipe: Option<usize>) -> Option<usize> {
        let fields = self.fields_mut(index)?;
        swipe::remove(fields, swipe)
    }

    /// Replaces a message's text, keeping the shown swipe in step as
    /// SillyTavern does when a message with swipes is edited.
    #[must_use]
    pub fn edit(&mut self, index: usize, text: &str) -> bool {
        let Some(fields) = self.fields_mut(index) else {
            return false;
        };
        fields.insert("mes".to_owned(), Value::String(text.to_owned()));
        if fields.contains_key("swipe_id") {
            swipe::ensure(fields);
            swipe::set_shown_text(fields, text);
        }
        true
    }

    /// Keeps a message out of the prompt, or lets it back in, by its
    /// `is_system` flag, which is what SillyTavern's hide and unhide set.
    #[must_use]
    pub fn set_hidden(&mut self, index: usize, hidden: bool) -> bool {
        let Some(fields) = self.fields_mut(index) else {
            return false;
        };
        fields.insert("is_system".to_owned(), Value::Bool(hidden));
        true
    }

    /// Drops a message.
    #[must_use]
    pub fn delete(&mut self, index: usize) -> bool {
        if index >= self.messages.len() {
            return false;
        }
        self.messages.remove(index);
        true
    }

    /// Adds a swipe to a message and returns its index. The shown swipe does
    /// not move, so [`Chat::pick_swipe`] shows the new one. Returns `None` for
    /// a message SillyTavern does not swipe, which is a user message or a small
    /// system message.
    pub fn add_swipe(&mut self, index: usize, text: &str, sent_at: Timestamp) -> Option<usize> {
        let keep_text = self.keeps_swipe_text();
        let fields = self.fields_mut(index)?;
        swipe::ensure(fields);
        swipe::sync_from_mes(fields, keep_text);
        swipe::add(fields, text, sent_at)
    }

    /// Shows one of a message's swipes: `mes` becomes that swipe's text,
    /// `swipe_id` the index, and the dates and `extra` come from its
    /// `swipe_info`. The swipe on show first takes the message's own text back,
    /// so an edit is not lost. Returns `false` when there is no such swipe.
    #[must_use]
    pub fn pick_swipe(&mut self, index: usize, swipe: usize) -> bool {
        let keep_text = self.keeps_swipe_text();
        let Some(fields) = self.fields_mut(index) else {
            return false;
        };
        swipe::ensure(fields);
        swipe::sync_from_mes(fields, keep_text);
        swipe::sync_to_mes(fields, swipe)
    }

    /// Puts each of `fields` in a message's `extra`, over what it held under
    /// the same key. Returns `false` when there is no such message.
    #[must_use]
    pub fn set_extra(&mut self, index: usize, fields: Map<String, Value>) -> bool {
        let Some(message) = self.fields_mut(index) else {
            return false;
        };
        let extra = message
            .entry("extra")
            .or_insert_with(|| Value::Object(Map::new()));
        if !extra.is_object() {
            *extra = Value::Object(Map::new());
        }
        if let Some(extra) = extra.as_object_mut() {
            extra.extend(fields);
        }
        true
    }

    /// Puts `value` in a message's `extra` under `key`, or takes the key out
    /// when `value` is `None`, the way SillyTavern deletes a key it no longer
    /// holds anything for, such as `extra.display_text` of a message whose
    /// translation is dropped. Returns `false` when there is no such message.
    #[must_use]
    pub fn set_extra_key(&mut self, index: usize, key: &str, value: Option<Value>) -> bool {
        match value {
            Some(value) => {
                let mut one = Map::new();
                one.insert(key.to_owned(), value);
                self.set_extra(index, one)
            }
            None => {
                let Some(message) = self.fields_mut(index) else {
                    return false;
                };
                if let Some(extra) = message.get_mut("extra").and_then(Value::as_object_mut) {
                    extra.shift_remove(key);
                }
                true
            }
        }
    }

    /// Puts `variables` in `chat_metadata.variables`, where SillyTavern saves
    /// the chat's own variables. Returns `false` for a chat with no header
    /// line, which has nowhere to keep them.
    #[must_use]
    pub fn set_variables(&mut self, variables: &Map<String, Value>) -> bool {
        let Some(metadata) = self.metadata_mut() else {
            return false;
        };
        metadata.insert("variables".to_owned(), Value::Object(variables.clone()));
        true
    }

    /// The chat up to and including message `through`, as SillyTavern's
    /// `saveChat` writes a branch or a checkpoint of it
    /// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/bookmarks.js#L185>):
    /// the header holds this chat's `chat_metadata` with `main_chat` and
    /// `integrity` set, beside the `user_name` and `character_name` of
    /// `unused` that `saveChat` writes. With a `swipe`, the last message shows
    /// that swipe, as `getBranchChatSnapshot` picks it. Answers `None` when
    /// there is no such message, or no such swipe.
    #[must_use]
    pub fn fork(
        &self,
        through: usize,
        swipe: Option<usize>,
        main_chat: &str,
        integrity: &str,
    ) -> Option<Self> {
        let messages = self.messages.get(..=through)?.to_vec();
        let mut metadata = self
            .header()
            .and_then(Header::metadata)
            .cloned()
            .unwrap_or_default();
        metadata.insert("main_chat".to_owned(), Value::from(main_chat));
        metadata.insert("integrity".to_owned(), Value::from(integrity));
        let mut header = Map::new();
        header.insert(METADATA.to_owned(), Value::Object(metadata));
        header.insert("user_name".to_owned(), Value::from("unused"));
        header.insert("character_name".to_owned(), Value::from("unused"));
        let mut forked = Self {
            header: Some(Value::Object(header)),
            messages,
        };
        if let Some(swipe) = swipe
            && !forked.pick_swipe(through, swipe)
        {
            return None;
        }
        Some(forked)
    }

    /// Records on message `index` the chat forked from it: a branch's name
    /// goes last in `extra.branches`, and a checkpoint's name becomes
    /// `extra.bookmark_link`, replacing an older one, as `createBranch` and
    /// `createNewBookmark` record them. Answers `false` when there is no such
    /// message.
    #[must_use]
    pub fn link(&mut self, index: usize, link: Link<'_>) -> bool {
        let Some(fields) = self.fields_mut(index) else {
            return false;
        };
        let extra = fields
            .entry("extra")
            .or_insert_with(|| Value::Object(Map::new()));
        if !extra.is_object() {
            *extra = Value::Object(Map::new());
        }
        let Value::Object(extra) = extra else {
            return false;
        };
        match link {
            Link::Branch(name) => {
                let branches = extra
                    .entry("branches")
                    .or_insert_with(|| Value::Array(Vec::new()));
                if !branches.is_array() {
                    *branches = Value::Array(Vec::new());
                }
                if let Value::Array(names) = branches {
                    names.push(Value::from(name));
                }
            }
            Link::Checkpoint(name) => {
                extra.insert("bookmark_link".to_owned(), Value::from(name));
            }
        }
        true
    }

    /// `chat_metadata` to write into, made when the header carries none or
    /// carries something that is no object. SillyTavern's own
    /// `chat_metadata` is always an object. `None` for a file that holds no
    /// header line, which has nowhere to keep it.
    pub(crate) fn metadata_mut(&mut self) -> Option<&mut Map<String, Value>> {
        let header = self.header.as_mut()?.as_object_mut()?;
        let found = header
            .entry("chat_metadata")
            .or_insert_with(|| Value::Object(Map::new()));
        if !found.is_object() {
            *found = Value::Object(Map::new());
        }
        found.as_object_mut()
    }

    /// `syncMesToSwipe`'s guard in `public/script.js`: a chat still on its
    /// greeting keeps the stored swipe text, so its macros resolve again.
    fn keeps_swipe_text(&self) -> bool {
        self.messages.len() > 1
            || self
                .header()
                .and_then(Header::metadata)
                .and_then(|metadata| metadata.get("tainted"))
                .is_some_and(message::is_truthy)
    }

    fn fields_mut(&mut self, index: usize) -> Option<&mut Map<String, Value>> {
        self.messages.get_mut(index)?.as_object_mut()
    }
}
