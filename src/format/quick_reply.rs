use serde_json::{Map, Value};

/// The version of a set file SillyTavern 1.19.0 reads as it stands. `loadSets`
/// migrates a file that carries another version, and `QuickReplySet.toJSON`
/// writes this one
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/quick-reply/src/QuickReplySet.js#L362>).
pub const VERSION: i64 = 2;

/// The colour `QuickReplySet` starts a set off with.
const TRANSPARENT: &str = "transparent";

/// Keys that identify a pre-rewrite quick reply set before migration.
const LEGACY_KEYS: [&str; 4] = [
    "quickReplySlots",
    "quickActionEnabled",
    "placeBeforeInputEnabled",
    "AutoInputInject",
];

/// One entry of a quick reply's context menu: another set to offer under the
/// reply, and whether the reply it stands for is sent after this one rather
/// than on its own, the shape of `QuickReplyContextLink`
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/quick-reply/src/QuickReplyContextLink.js>).
///
/// SillyTavern holds the set itself here and writes its name, so an entry whose
/// set is gone is written without one and is dropped when it is read again.
/// taverne keeps the name it read, whether or not a set has it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ContextLink {
    /// The name of the set the entry offers.
    pub set: String,
    pub is_chained: bool,
    kept: Map<String, Value>,
}

impl ContextLink {
    /// The entry that offers the set `set`, whose reply is sent after this
    /// one rather than on its own when `is_chained`.
    pub fn new(set: impl Into<String>, is_chained: bool) -> Self {
        Self {
            set: set.into(),
            is_chained,
            kept: Map::new(),
        }
    }

    /// Reads one context menu entry.
    pub fn from_fields(fields: &Map<String, Value>) -> Self {
        Self {
            set: text(fields, "set"),
            is_chained: flag(fields, "isChained", false),
            kept: fields.clone(),
        }
    }

    /// The entry as `QuickReplyContextLink.toJSON` writes it, over the keys the
    /// file carried.
    pub fn to_fields(&self) -> Map<String, Value> {
        let mut fields = self.kept.clone();
        fields.insert("set".to_owned(), self.set.clone().into());
        fields.insert("isChained".to_owned(), self.is_chained.into());
        fields
    }
}

/// One quick reply: the button, the STscript it runs, and when it runs without
/// being pressed. The shape of `QuickReply`
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/quick-reply/src/QuickReply.js#L1902>).
#[derive(Clone, Debug, PartialEq)]
pub struct QuickReply {
    /// The reply's number within its set, which [`Set::id_index`] hands out.
    /// SillyTavern writes no `id` for a reply that has none.
    pub id: Option<i64>,
    /// The Font Awesome class of the reply's icon, or none for a reply that
    /// shows no icon, which SillyTavern writes no `icon` for.
    pub icon: Option<String>,
    /// Whether the label is shown beside the icon.
    pub show_label: bool,
    /// The button's text.
    pub label: String,
    /// The button's tooltip.
    pub title: String,
    /// The STscript the reply runs.
    pub message: String,
    pub context_list: Vec<ContextLink>,
    /// Whether the reply is kept out of the automatic runs that
    /// `AutoExecuteHandler` makes.
    pub prevent_auto_execute: bool,
    /// Whether the button is hidden, which leaves the reply to its automatic
    /// runs and to STscript.
    pub is_hidden: bool,
    pub execute_on_startup: bool,
    pub execute_on_user: bool,
    pub execute_on_ai: bool,
    pub execute_on_chat_change: bool,
    pub execute_on_group_member_draft: bool,
    pub execute_on_new_chat: bool,
    pub execute_before_generation: bool,
    /// The id a SillyTavern automation triggers the reply by, empty for none.
    pub automation_id: String,
    kept: Map<String, Value>,
}

impl Default for QuickReply {
    /// What a `new QuickReply()` holds. Every flag is off but
    /// `preventAutoExecute`, which SillyTavern starts on, so a reply added to a
    /// set does not run by itself.
    fn default() -> Self {
        Self {
            id: None,
            icon: None,
            show_label: false,
            label: String::new(),
            title: String::new(),
            message: String::new(),
            context_list: Vec::new(),
            prevent_auto_execute: true,
            is_hidden: false,
            execute_on_startup: false,
            execute_on_user: false,
            execute_on_ai: false,
            execute_on_chat_change: false,
            execute_on_group_member_draft: false,
            execute_on_new_chat: false,
            execute_before_generation: false,
            automation_id: String::new(),
            kept: Map::new(),
        }
    }
}

impl QuickReply {
    /// The reply numbered `id` under `label`, running `message`, which is
    /// what a set adds when a command asks for a new reply: every flag off
    /// but `preventAutoExecute`, as a `new QuickReply()` has them.
    pub fn new(id: i64, label: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            id: Some(id),
            label: label.into(),
            message: message.into(),
            ..Self::default()
        }
    }

    /// Reads one quick reply. A key the file lacks reads as the default
    /// `QuickReply` holds, which is what SillyTavern's `QuickReply.from` leaves
    /// it at.
    pub fn from_fields(fields: &Map<String, Value>) -> Self {
        let fresh = Self::default();
        Self {
            id: fields.get("id").and_then(Value::as_i64),
            icon: fields
                .get("icon")
                .and_then(Value::as_str)
                .map(str::to_owned),
            show_label: flag(fields, "showLabel", fresh.show_label),
            label: text(fields, "label"),
            title: text(fields, "title"),
            message: text(fields, "message"),
            context_list: links(fields.get("contextList")),
            prevent_auto_execute: flag(fields, "preventAutoExecute", fresh.prevent_auto_execute),
            is_hidden: flag(fields, "isHidden", fresh.is_hidden),
            execute_on_startup: flag(fields, "executeOnStartup", fresh.execute_on_startup),
            execute_on_user: flag(fields, "executeOnUser", fresh.execute_on_user),
            execute_on_ai: flag(fields, "executeOnAi", fresh.execute_on_ai),
            execute_on_chat_change: flag(
                fields,
                "executeOnChatChange",
                fresh.execute_on_chat_change,
            ),
            execute_on_group_member_draft: flag(
                fields,
                "executeOnGroupMemberDraft",
                fresh.execute_on_group_member_draft,
            ),
            execute_on_new_chat: flag(fields, "executeOnNewChat", fresh.execute_on_new_chat),
            execute_before_generation: flag(
                fields,
                "executeBeforeGeneration",
                fresh.execute_before_generation,
            ),
            automation_id: text(fields, "automationId"),
            kept: fields.clone(),
        }
    }

    /// The reply as `QuickReply.toJSON` writes it, over the keys the file
    /// carried. `id` and `icon` are left out when the reply has none, as
    /// `JSON.stringify` drops a key holding `undefined`.
    pub fn to_fields(&self) -> Map<String, Value> {
        let mut fields = self.kept.clone();
        put(&mut fields, "id", self.id.map(Value::from));
        put(&mut fields, "icon", self.icon.clone().map(Value::from));
        let written = [
            ("showLabel", Value::from(self.show_label)),
            ("label", self.label.clone().into()),
            ("title", self.title.clone().into()),
            ("message", self.message.clone().into()),
            ("contextList", written(&self.context_list)),
            ("preventAutoExecute", self.prevent_auto_execute.into()),
            ("isHidden", self.is_hidden.into()),
            ("executeOnStartup", self.execute_on_startup.into()),
            ("executeOnUser", self.execute_on_user.into()),
            ("executeOnAi", self.execute_on_ai.into()),
            ("executeOnChatChange", self.execute_on_chat_change.into()),
            (
                "executeOnGroupMemberDraft",
                self.execute_on_group_member_draft.into(),
            ),
            ("executeOnNewChat", self.execute_on_new_chat.into()),
            (
                "executeBeforeGeneration",
                self.execute_before_generation.into(),
            ),
            ("automationId", self.automation_id.clone().into()),
        ];
        for (key, value) in written {
            fields.insert(key.to_owned(), value);
        }
        fields
    }
}

/// A set of quick replies, the shape of one `QuickReplies/<name>.json`.
///
/// Every key the file carried is kept, so a write puts each one back where it
/// was. SillyTavern's own save writes the keys of `QuickReplySet.toJSON` and
/// nothing else, so a key it does not know is lost the next time it saves the
/// set; taverne keeps it.
#[derive(Clone, Debug, PartialEq)]
pub struct Set {
    pub name: String,
    /// Whether pressing a reply only fills the input rather than sending it.
    pub disable_send: bool,
    /// Whether the reply's text goes before what the input already holds.
    pub place_before_input: bool,
    /// Whether what the input holds is injected into the reply as `{{input}}`.
    pub inject_input: bool,
    /// The CSS colour of the set's buttons, [`TRANSPARENT`] for the theme's own.
    pub color: String,
    /// Whether [`Self::color`] paints only the button's border.
    pub only_border_color: bool,
    /// The replies of the set, the `qrList` of the file.
    pub replies: Vec<QuickReply>,
    /// The last [`QuickReply::id`] handed out, which the next reply counts on
    /// from.
    pub id_index: i64,
    kept: Map<String, Value>,
}

impl Default for Set {
    /// What a `new QuickReplySet()` holds.
    fn default() -> Self {
        Self {
            name: String::new(),
            disable_send: false,
            place_before_input: false,
            inject_input: false,
            color: TRANSPARENT.to_owned(),
            only_border_color: false,
            replies: Vec::new(),
            id_index: 0,
            kept: Map::new(),
        }
    }
}

impl Set {
    /// An empty set under `name`, holding what a `new QuickReplySet()` holds.
    /// [`Self::to_fields`] writes it with the keys `QuickReplySet.toJSON`
    /// writes, in that order, since it carries none of its own yet.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    /// Reads a set file. A file whose `version` is not [`VERSION`] and that
    /// carries legacy pre-rewrite schema markers is read as `loadSets` migrates
    /// it, from the keys SillyTavern wrote before the quick reply extension was
    /// rewritten.
    pub fn from_fields(fields: &Map<String, Value>) -> Self {
        if !is_current_version(fields.get("version")) && has_legacy_markers(fields) {
            return Self::migrated(fields);
        }
        let fresh = Self::default();
        Self {
            name: text(fields, "name"),
            disable_send: flag(fields, "disableSend", fresh.disable_send),
            place_before_input: flag(fields, "placeBeforeInput", fresh.place_before_input),
            inject_input: flag(fields, "injectInput", fresh.inject_input),
            color: fields
                .get("color")
                .and_then(Value::as_str)
                .unwrap_or(TRANSPARENT)
                .to_owned(),
            only_border_color: flag(fields, "onlyBorderColor", fresh.only_border_color),
            replies: replies(fields.get("qrList")),
            id_index: fields
                .get("idIndex")
                .and_then(Value::as_i64)
                .unwrap_or(fresh.id_index),
            kept: fields.clone(),
        }
    }

    /// The set as `loadSets` reads one written before the rewrite: the three
    /// flags from the keys that held them, and a reply per `quickReplySlots`
    /// entry, numbered from one
    /// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/quick-reply/index.js#L64>).
    ///
    /// The keys the old file held are dropped, as SillyTavern's own save drops
    /// them: a file that kept both would carry the same replies twice.
    fn migrated(fields: &Map<String, Value>) -> Self {
        Self {
            name: text(fields, "name"),
            disable_send: flag(fields, "quickActionEnabled", false),
            place_before_input: flag(fields, "placeBeforeInputEnabled", false),
            inject_input: flag(fields, "AutoInputInject", false),
            replies: slots(fields.get("quickReplySlots")),
            ..Self::default()
        }
    }

    /// The set as a quick reply folder writes it: the keys the file carried,
    /// the keys of `QuickReplySet.toJSON` over them, and any of those the file
    /// lacked added at the end in the order that method writes them.
    pub fn to_fields(&self) -> Map<String, Value> {
        let mut fields = self.kept.clone();
        let written = [
            ("version", Value::from(VERSION)),
            ("name", self.name.clone().into()),
            ("disableSend", self.disable_send.into()),
            ("placeBeforeInput", self.place_before_input.into()),
            ("injectInput", self.inject_input.into()),
            ("color", self.color.clone().into()),
            ("onlyBorderColor", self.only_border_color.into()),
            (
                "qrList",
                Value::Array(self.replies.iter().map(replied).collect()),
            ),
            ("idIndex", self.id_index.into()),
        ];
        for (key, value) in written {
            fields.insert(key.to_owned(), value);
        }
        fields
    }
}

fn is_current_version(value: Option<&Value>) -> bool {
    let Some(Value::Number(number)) = value else {
        return false;
    };
    if let Some(whole) = number.as_i64() {
        return whole == VERSION;
    }
    number
        .as_f64()
        .is_some_and(|float| float.is_finite() && float.fract() == 0.0 && float == VERSION as f64)
}

fn has_legacy_markers(fields: &Map<String, Value>) -> bool {
    !fields.contains_key("qrList") && LEGACY_KEYS.iter().any(|key| fields.contains_key(*key))
}

fn replied(reply: &QuickReply) -> Value {
    Value::Object(reply.to_fields())
}

fn written(links: &[ContextLink]) -> Value {
    Value::Array(
        links
            .iter()
            .map(|link| Value::Object(link.to_fields()))
            .collect(),
    )
}

fn links(found: Option<&Value>) -> Vec<ContextLink> {
    objects(found).map(ContextLink::from_fields).collect()
}

fn replies(found: Option<&Value>) -> Vec<QuickReply> {
    objects(found).map(QuickReply::from_fields).collect()
}

/// A reply per entry of an old file's `quickReplySlots`, with the keys
/// `loadSets` takes each one from. The rest of the reply is what a new
/// `QuickReply` holds, so `preventAutoExecute` comes out on.
fn slots(found: Option<&Value>) -> Vec<QuickReply> {
    objects(found)
        .enumerate()
        .map(|(index, slot)| QuickReply {
            id: Some(i64::try_from(index).unwrap_or(i64::MAX).saturating_add(1)),
            label: text(slot, "label"),
            title: text(slot, "title"),
            message: text(slot, "mes"),
            is_hidden: flag(slot, "hidden", false),
            execute_on_startup: flag(slot, "autoExecute_appStartup", false),
            execute_on_user: flag(slot, "autoExecute_userMessage", false),
            execute_on_ai: flag(slot, "autoExecute_botMessage", false),
            execute_on_chat_change: flag(slot, "autoExecute_chatLoad", false),
            execute_on_group_member_draft: flag(slot, "autoExecute_groupMemberDraft", false),
            execute_on_new_chat: flag(slot, "autoExecute_newChat", false),
            execute_before_generation: flag(slot, "autoExecute_beforeGeneration", false),
            automation_id: text(slot, "automationId"),
            context_list: menu(slot.get("contextMenu")),
            ..QuickReply::default()
        })
        .collect()
}

/// A context menu entry per entry of an old file's `contextMenu`, which held
/// the set's name as `preset` and the chaining as `chain`.
fn menu(found: Option<&Value>) -> Vec<ContextLink> {
    objects(found)
        .map(|entry| ContextLink {
            set: text(entry, "preset"),
            is_chained: flag(entry, "chain", false),
            kept: Map::new(),
        })
        .collect()
}

fn objects(found: Option<&Value>) -> impl Iterator<Item = &Map<String, Value>> {
    found
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(Value::as_object)
}

fn put(fields: &mut Map<String, Value>, key: &str, value: Option<Value>) {
    match value {
        Some(value) => fields.insert(key.to_owned(), value),
        None => fields.shift_remove(key),
    };
}

fn text(fields: &Map<String, Value>, key: &str) -> String {
    fields
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn flag(fields: &Map<String, Value>, key: &str, missing: bool) -> bool {
    fields.get(key).and_then(Value::as_bool).unwrap_or(missing)
}
