use serde::Serialize;
use serde_json::ser::{PrettyFormatter, Serializer};
use serde_json::{Map, Value};

use crate::format::chat::{is_truthy, mark, unmark};

/// How a group picks who speaks next, `group_activation_strategy` in
/// SillyTavern's `public/scripts/group-chats.js`
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/group-chats.js#L122>).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Activation {
    /// The members the last message names, then each by talkativeness.
    #[default]
    Natural,
    /// Every member in the order of the list.
    List,
    /// Only the member the user picks.
    Manual,
    /// One member who has not spoken since the user last did.
    Pooled,
}

/// How a group builds the prompt from its members' cards,
/// `group_generation_mode` in SillyTavern's `public/scripts/group-chats.js`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Generation {
    /// The speaking member's card alone.
    #[default]
    Swap,
    /// Every member's card, one after the other.
    Append,
    /// Every member's card, muted members' included.
    AppendDisabled,
}

const ACTIVATIONS: [Activation; 4] = [
    Activation::Natural,
    Activation::List,
    Activation::Manual,
    Activation::Pooled,
];

const GENERATIONS: [Generation; 3] = [
    Generation::Swap,
    Generation::Append,
    Generation::AppendDisabled,
];

/// What a new group is made with: the body SillyTavern's `/api/groups/create`
/// reads, each field left out there taking the default it gives
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/groups.js#L163>).
#[derive(Clone, Debug, PartialEq)]
pub struct NewGroup {
    /// `New Group` when left out.
    pub name: Option<String>,
    /// The card files of the members, `Ada.png` and so on.
    pub members: Vec<String>,
    /// Left out of the file when there is none.
    pub avatar_url: Option<String>,
    pub allow_self_responses: bool,
    pub activation: Activation,
    pub generation: Generation,
    /// The muted members, by card file.
    pub disabled_members: Vec<String>,
    /// Left out of the file when there is none.
    pub fav: Option<bool>,
    /// The chat the group opens on: the group's id when left out.
    pub chat_id: Option<String>,
    /// The group's chats: the group's id alone when left out.
    pub chats: Option<Vec<String>>,
    /// Seconds between turns in auto mode.
    pub auto_mode_delay: u64,
    pub generation_mode_join_prefix: String,
    pub generation_mode_join_suffix: String,
}

impl Default for NewGroup {
    fn default() -> Self {
        Self {
            name: None,
            members: Vec::new(),
            avatar_url: None,
            allow_self_responses: false,
            activation: Activation::Natural,
            generation: Generation::Swap,
            disabled_members: Vec::new(),
            fav: None,
            chat_id: None,
            chats: None,
            auto_mode_delay: 5,
            generation_mode_join_prefix: String::new(),
            generation_mode_join_suffix: String::new(),
        }
    }
}

impl NewGroup {
    /// The group's file contents under `id`, keys in the order
    /// `/api/groups/create` writes them.
    pub(super) fn into_group(self, id: &str) -> Group {
        let mut fields = Map::new();
        let mut put = |key: &str, value: Value| {
            fields.insert(key.to_owned(), value);
        };
        put("id", id.into());
        put(
            "name",
            self.name.unwrap_or_else(|| "New Group".to_owned()).into(),
        );
        put("members", self.members.into());
        if let Some(avatar) = self.avatar_url {
            put("avatar_url", avatar.into());
        }
        put("allow_self_responses", self.allow_self_responses.into());
        put(
            "activation_strategy",
            number_of(&ACTIVATIONS, self.activation),
        );
        put("generation_mode", number_of(&GENERATIONS, self.generation));
        put("disabled_members", self.disabled_members.into());
        if let Some(fav) = self.fav {
            put("fav", fav.into());
        }
        put(
            "chat_id",
            self.chat_id.unwrap_or_else(|| id.to_owned()).into(),
        );
        put(
            "chats",
            self.chats.unwrap_or_else(|| vec![id.to_owned()]).into(),
        );
        put("auto_mode_delay", self.auto_mode_delay.into());
        put(
            "generation_mode_join_prefix",
            self.generation_mode_join_prefix.into(),
        );
        put(
            "generation_mode_join_suffix",
            self.generation_mode_join_suffix.into(),
        );
        Group(fields)
    }
}

/// A group: the JSON object of `groups/<id>.json`, every key kept where it is,
/// so that a group read and written back is the file it was.
#[derive(Clone, Debug, PartialEq)]
pub struct Group(Map<String, Value>);

impl Group {
    /// The group the object `fields` describes, as SillyTavern's
    /// `/api/groups/edit` takes it. `None` when it names no `id`, which
    /// SillyTavern turns down too, or one that is not a string.
    #[must_use]
    pub fn from_fields(fields: Map<String, Value>) -> Option<Self> {
        fields
            .get("id")
            .and_then(Value::as_str)
            .is_some_and(|id| !id.is_empty())
            .then_some(Self(fields))
    }

    /// The object as it is written to the group's file.
    #[must_use]
    pub fn fields(&self) -> &Map<String, Value> {
        &self.0
    }

    /// The object, to change and hand back to [`Self::from_fields`].
    #[must_use]
    pub fn into_fields(self) -> Map<String, Value> {
        self.0
    }

    /// The group's id, which names its file.
    #[must_use]
    pub fn id(&self) -> &str {
        self.text("id").unwrap_or_default()
    }

    #[must_use]
    pub fn name(&self) -> &str {
        self.text("name").unwrap_or_default()
    }

    /// The card files of the members, in the group's order.
    #[must_use]
    pub fn members(&self) -> Vec<&str> {
        self.texts("members")
    }

    /// The card files of the members who are muted.
    #[must_use]
    pub fn muted(&self) -> Vec<&str> {
        self.texts("disabled_members")
    }

    /// `None` for a strategy SillyTavern does not know, under which it lets
    /// nobody speak on their own.
    #[must_use]
    pub fn activation(&self) -> Option<Activation> {
        self.pick("activation_strategy", &ACTIVATIONS)
    }

    /// `None` for a mode SillyTavern does not know.
    #[must_use]
    pub fn generation(&self) -> Option<Generation> {
        self.pick("generation_mode", &GENERATIONS)
    }

    #[must_use]
    pub fn allows_self_responses(&self) -> bool {
        self.flag("allow_self_responses")
    }

    #[must_use]
    pub fn is_favorite(&self) -> bool {
        self.flag("fav")
    }

    /// The chat the group is on.
    #[must_use]
    pub fn chat_id(&self) -> &str {
        self.text("chat_id").unwrap_or_default()
    }

    /// The names of the group's chats, the files of `group chats` without
    /// `.jsonl`, oldest first.
    #[must_use]
    pub fn chats(&self) -> Vec<&str> {
        self.texts("chats")
    }

    pub(super) fn set(&mut self, key: &str, value: Value) {
        self.0.insert(key.to_owned(), value);
    }

    /// Points the group at `chats` and the chat `current`.
    pub(super) fn set_chats(&mut self, chats: Vec<String>, current: String) {
        self.set("chat_id", current.into());
        self.set("chats", chats.into());
    }

    /// The file's text, as `JSON.stringify(group, null, 4)` writes it.
    pub(super) fn render(&self) -> String {
        let mut written = Vec::new();
        let mut out =
            Serializer::with_formatter(&mut written, PrettyFormatter::with_indent(b"    "));
        let rendered = self.0.serialize(&mut out).map(|()| written);
        unmark(&String::from_utf8_lossy(&rendered.unwrap_or_default())).into_owned()
    }

    /// The group a file holds, or `None` when the text is no JSON object
    /// with an `id`.
    pub(super) fn parse(text: &str) -> Option<Self> {
        match serde_json::from_str(&mark(text)).ok()? {
            Value::Object(fields) => Self::from_fields(fields),
            _ => None,
        }
    }

    fn text(&self, key: &str) -> Option<&str> {
        self.0.get(key).and_then(Value::as_str)
    }

    fn texts(&self, key: &str) -> Vec<&str> {
        self.0
            .get(key)
            .and_then(Value::as_array)
            .map(|items| items.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default()
    }

    fn flag(&self, key: &str) -> bool {
        self.0.get(key).is_some_and(is_truthy)
    }

    fn pick<T: Copy>(&self, key: &str, table: &[T]) -> Option<T> {
        let number = self.0.get(key)?.as_u64()?;
        table.get(usize::try_from(number).ok()?).copied()
    }
}

fn number_of<T: PartialEq>(table: &[T], value: T) -> Value {
    table
        .iter()
        .position(|known| *known == value)
        .unwrap_or_default()
        .into()
}
