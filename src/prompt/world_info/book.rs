//! Lorebooks, as a world file in `worlds/` and a card's `character_book` hold
//! them. Both read into one shape, by the names and defaults of SillyTavern's
//! `public/scripts/world-info.js` and `convertCharacterBook`
//! (<https://github.com/SillyTavern/SillyTavern/blob/release/public/scripts/world-info.js>).

use serde_json::{Map, Value};

/// `newEntryTemplate`'s `order`.
const DEFAULT_ORDER: i64 = 100;
/// `DEFAULT_DEPTH`, the depth an `AtDepth` entry takes when it names none.
const DEFAULT_DEPTH: usize = 4;
/// `newEntryTemplate`'s `probability`, which is also the highest one.
const CERTAIN: i64 = 100;

/// Which selection a book came from. The activation pass takes chat lore
/// first, then character lore, then global lore, as `getSortedEntries` does
/// under its default `character_first` strategy.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum Group {
    /// The book the chat names in its metadata.
    Chat,
    /// The book the card links and the one it carries.
    Character,
    /// The user's global selection.
    Global,
}

/// What an entry's secondary keys decide, `world_info_logic`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Logic {
    /// `AND_ANY`: one secondary key has to match.
    #[default]
    AndAny,
    /// `NOT_ALL`: one secondary key has to be missing.
    NotAll,
    /// `NOT_ANY`: every secondary key has to be missing.
    NotAny,
    /// `AND_ALL`: every secondary key has to match.
    AndAll,
}

/// Whose turn an entry at a depth is injected as,
/// `extension_prompt_roles`.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum Role {
    #[default]
    System,
    User,
    Assistant,
}

/// Where an active entry belongs in the prompt, `world_info_position`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum Place {
    /// `before`: above the character definition.
    #[default]
    Before,
    /// `after`: below the character definition.
    After,
    /// `ANTop`: above the author's note.
    AnTop,
    /// `ANBottom`: below the author's note.
    AnBottom,
    /// `atDepth`: `depth` messages from the end of the chat, as `role`.
    AtDepth { depth: usize, role: Role },
    /// `EMTop`: above the dialogue examples.
    EmTop,
    /// `EMBottom`: below the dialogue examples.
    EmBottom,
    /// `outlet`: wherever the named outlet sits.
    Outlet(String),
}

/// A world info feature this pass leaves out of scope, named on every entry
/// that asks for it. Issue #23 leaves the five out and issue #42 adds them
/// (<https://github.com/pgoell/taverne/issues/23>).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Feature {
    /// `useProbability` with a `probability` under 100: a roll decides.
    Probability,
    /// A non-empty `group`: an inclusion group picks one winner.
    InclusionGroup,
    /// `sticky`: the entry stays active for that many messages.
    Sticky,
    /// `cooldown`: the entry cannot activate again for that many messages.
    Cooldown,
    /// `delay`: the entry activates only once the chat is that long.
    Delay,
    /// `vectorized`: a vector search activates the entry, not a keyword.
    Vectorized,
    /// `delayUntilRecursion`: only a later recursion pass may activate it.
    DelayUntilRecursion,
}

impl Feature {
    /// Whether the feature decides on its own whether the entry activates, so
    /// that taking the entry as plain would put text in the prompt that
    /// SillyTavern leaves out. Such an entry stays out of the result and is
    /// reported; the rest activate as plain, with the feature ignored.
    pub fn withholds(self) -> bool {
        matches!(self, Self::Vectorized | Self::DelayUntilRecursion)
    }
}

/// One lorebook entry.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// The entry's id within its book (`uid`).
    pub uid: i64,
    /// The primary keys (`key`), any of which activates the entry.
    pub keys: Vec<String>,
    /// The secondary keys (`keysecondary`), which [`Entry::logic`] weighs once
    /// a primary key has matched.
    pub secondary_keys: Vec<String>,
    /// The entry's title: the world file's `comment`, the spec's `name`.
    pub title: String,
    /// The text the entry puts in the prompt.
    pub content: String,
    /// Whether the entry activates without a key matching.
    pub constant: bool,
    /// Whether the secondary keys count at all.
    pub selective: bool,
    pub logic: Logic,
    /// The sort order: a higher one is weighed first.
    pub order: i64,
    pub place: Place,
    /// Whether the entry is switched off (`disable`).
    pub disabled: bool,
    /// Whether the entry goes in even once the budget is spent.
    pub ignore_budget: bool,
    /// How many of the newest messages to scan (`scanDepth`), or `None` to
    /// take the global setting.
    pub scan_depth: Option<usize>,
    /// `caseSensitive`, or `None` to take the global setting.
    pub case_sensitive: Option<bool>,
    /// `matchWholeWords`, or `None` to take the global setting.
    pub match_whole_words: Option<bool>,
    /// The out-of-scope features the entry asks for.
    pub unsupported: Vec<Feature>,
}

impl Default for Entry {
    /// The defaults of `newEntryTemplate`, which is what a field a book leaves
    /// out falls back to.
    fn default() -> Self {
        Self {
            uid: 0,
            keys: Vec::new(),
            secondary_keys: Vec::new(),
            title: String::new(),
            content: String::new(),
            constant: false,
            selective: true,
            logic: Logic::AndAny,
            order: DEFAULT_ORDER,
            place: Place::Before,
            disabled: false,
            ignore_budget: false,
            scan_depth: None,
            case_sensitive: None,
            match_whole_words: None,
            unsupported: Vec::new(),
        }
    }
}

/// A lorebook: a name the result reports entries under, where it came from,
/// and its entries in the order the file holds them.
#[derive(Clone, Debug, PartialEq)]
pub struct Book {
    pub name: String,
    pub group: Group,
    pub entries: Vec<Entry>,
}

impl Book {
    /// Reads a world file, `{"entries": {"0": {...}}}`. A field an entry
    /// leaves out takes its [`Entry::default`] value, and a field of the wrong
    /// type counts as left out, so a hand-written file reads as far as it can
    /// rather than not at all.
    pub fn read(name: &str, group: Group, raw: &Value) -> Self {
        let entries = match raw.get("entries") {
            Some(Value::Object(fields)) => fields
                .iter()
                .enumerate()
                .filter_map(|(index, (key, value))| {
                    let fields = value.as_object()?;
                    let uid = whole(fields.get("uid"))
                        .or_else(|| key.parse().ok())
                        .unwrap_or_else(|| at(index));
                    Some(Entry::read(uid, fields))
                })
                .collect(),
            _ => Vec::new(),
        };
        Self {
            name: name.to_owned(),
            group,
            entries,
        }
    }

    /// Reads a card's `character_book`, the V2 spec's shape, through
    /// `convertCharacterBook`'s mapping onto the world file's names. The book
    /// is named after itself, or after the card when it carries no name.
    ///
    /// An entry is on only when its `enabled` is `true`: the spec requires the
    /// field, and `convertCharacterBook` reads a missing one as off.
    pub fn from_character_book(card_name: &str, group: Group, raw: &Value) -> Self {
        let named = text(raw.get("name")).filter(|name| !name.is_empty());
        let entries = raw
            .get("entries")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .enumerate()
                    .filter_map(|(index, item)| {
                        let fields = from_spec(item.as_object()?, index);
                        Some(Entry::read(whole(fields.get("uid")).unwrap_or(0), &fields))
                    })
                    .collect()
            })
            .unwrap_or_default();
        Self {
            name: named.unwrap_or_else(|| card_name.to_owned()),
            group,
            entries,
        }
    }
}

impl Entry {
    fn read(uid: i64, fields: &Map<String, Value>) -> Self {
        let base = Self::default();
        Self {
            uid,
            keys: list(fields.get("key")),
            secondary_keys: list(fields.get("keysecondary")),
            title: text(fields.get("comment")).unwrap_or_default(),
            content: text(fields.get("content")).unwrap_or_default(),
            constant: flag(fields.get("constant")).unwrap_or(base.constant),
            selective: flag(fields.get("selective")).unwrap_or(base.selective),
            logic: logic(fields.get("selectiveLogic")),
            order: whole(fields.get("order")).unwrap_or(base.order),
            place: place(fields),
            disabled: flag(fields.get("disable")).unwrap_or(base.disabled),
            ignore_budget: flag(fields.get("ignoreBudget")).unwrap_or(base.ignore_budget),
            scan_depth: count(fields.get("scanDepth")),
            case_sensitive: flag(fields.get("caseSensitive")),
            match_whole_words: flag(fields.get("matchWholeWords")),
            unsupported: unsupported(fields),
        }
    }
}

/// The V2 entry under the world file's own names, as `convertCharacterBook`
/// maps it: the spec's names renamed, `enabled` turned into `disable`, the
/// `position` string turned into a number, and the `extensions` keys over the
/// rest.
fn from_spec(fields: &Map<String, Value>, index: usize) -> Map<String, Value> {
    const RENAMED: [(&str, &str); 3] = [
        ("keys", "key"),
        ("secondary_keys", "keysecondary"),
        ("insertion_order", "order"),
    ];
    const FROM_EXTENSIONS: [(&str, &str); 15] = [
        ("position", "position"),
        ("depth", "depth"),
        ("role", "role"),
        ("selectiveLogic", "selectiveLogic"),
        ("scan_depth", "scanDepth"),
        ("case_sensitive", "caseSensitive"),
        ("match_whole_words", "matchWholeWords"),
        ("probability", "probability"),
        ("useProbability", "useProbability"),
        ("group", "group"),
        ("sticky", "sticky"),
        ("cooldown", "cooldown"),
        ("delay", "delay"),
        ("vectorized", "vectorized"),
        ("delay_until_recursion", "delayUntilRecursion"),
    ];
    let mut out = fields.clone();
    for (from, to) in RENAMED {
        if let Some(value) = fields.get(from) {
            out.insert(to.to_owned(), value.clone());
        }
    }
    let before = text(fields.get("position")).as_deref() == Some("before_char");
    out.insert(
        "comment".to_owned(),
        text(fields.get("name")).unwrap_or_default().into(),
    );
    out.insert(
        "uid".to_owned(),
        whole(fields.get("id")).unwrap_or_else(|| at(index)).into(),
    );
    out.insert(
        "disable".to_owned(),
        (!flag(fields.get("enabled")).unwrap_or(false)).into(),
    );
    out.insert("position".to_owned(), i64::from(!before).into());
    if let Some(extensions) = fields.get("extensions").and_then(Value::as_object) {
        for (from, to) in FROM_EXTENSIONS {
            if let Some(value) = extensions.get(from) {
                out.insert(to.to_owned(), value.clone());
            }
        }
    }
    out
}

/// The features of [`Feature`] the entry's fields ask for, each read as
/// `checkWorldInfo` reads it.
fn unsupported(fields: &Map<String, Value>) -> Vec<Feature> {
    let rolled = flag(fields.get("useProbability")).unwrap_or(true)
        && whole(fields.get("probability")).unwrap_or(CERTAIN) < CERTAIN;
    let grouped = text(fields.get("group")).is_some_and(|group| !group.trim().is_empty());
    [
        (Feature::Probability, rolled),
        (Feature::InclusionGroup, grouped),
        (Feature::Sticky, timer(fields.get("sticky"))),
        (Feature::Cooldown, timer(fields.get("cooldown"))),
        (Feature::Delay, timer(fields.get("delay"))),
        (
            Feature::Vectorized,
            flag(fields.get("vectorized")) == Some(true),
        ),
        (
            Feature::DelayUntilRecursion,
            timer(fields.get("delayUntilRecursion"))
                || flag(fields.get("delayUntilRecursion")) == Some(true),
        ),
    ]
    .into_iter()
    .filter_map(|(feature, asked)| asked.then_some(feature))
    .collect()
}

fn place(fields: &Map<String, Value>) -> Place {
    match whole(fields.get("position")).unwrap_or(0) {
        1 => Place::After,
        2 => Place::AnTop,
        3 => Place::AnBottom,
        4 => Place::AtDepth {
            depth: count(fields.get("depth")).unwrap_or(DEFAULT_DEPTH),
            role: role(fields.get("role")),
        },
        5 => Place::EmTop,
        6 => Place::EmBottom,
        7 => Place::Outlet(text(fields.get("outlet")).unwrap_or_default()),
        _ => Place::Before,
    }
}

fn logic(value: Option<&Value>) -> Logic {
    match whole(value).unwrap_or(0) {
        1 => Logic::NotAll,
        2 => Logic::NotAny,
        3 => Logic::AndAll,
        _ => Logic::AndAny,
    }
}

/// The role, as the number `extension_prompt_roles` gives it or as its name.
fn role(value: Option<&Value>) -> Role {
    let named = text(value).map(|name| name.to_ascii_lowercase());
    match (whole(value), named.as_deref()) {
        (Some(1), _) | (_, Some("user")) => Role::User,
        (Some(2), _) | (_, Some("assistant")) => Role::Assistant,
        _ => Role::System,
    }
}

fn at(index: usize) -> i64 {
    i64::try_from(index).unwrap_or_default()
}

fn text(value: Option<&Value>) -> Option<String> {
    value.and_then(Value::as_str).map(str::to_owned)
}

fn list(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

fn whole(value: Option<&Value>) -> Option<i64> {
    match value? {
        Value::Number(number) => number.as_i64(),
        Value::String(text) => text.parse().ok(),
        _ => None,
    }
}

fn flag(value: Option<&Value>) -> Option<bool> {
    match value? {
        Value::Bool(flag) => Some(*flag),
        Value::String(text) => text.parse().ok(),
        _ => None,
    }
}

/// A count that cannot be negative. A negative one counts as left out, so it
/// falls back to the global setting rather than to a number of its own.
fn count(value: Option<&Value>) -> Option<usize> {
    usize::try_from(whole(value)?).ok()
}

/// Whether a timer field is set to a number of messages.
fn timer(value: Option<&Value>) -> bool {
    whole(value).is_some_and(|messages| messages > 0)
}
