//! Lorebooks, as a world file in `worlds/` and a card's `character_book` hold
//! them. Both read into one shape, by the names and defaults of SillyTavern's
//! `public/scripts/world-info.js` and `convertCharacterBook`
//! (<https://github.com/SillyTavern/SillyTavern/blob/release/public/scripts/world-info.js>).

use serde::Serialize;
use serde_json::Value;

use super::fields;

/// `newWorldInfoEntryDefinition`'s `order`.
pub(super) const DEFAULT_ORDER: i64 = 100;
/// `DEFAULT_DEPTH`, the depth an [`Place::AtDepth`] entry takes when it names
/// none.
pub(super) const DEFAULT_DEPTH: usize = 4;
/// `newWorldInfoEntryDefinition`'s `probability`, which is also the highest
/// one.
pub(super) const CERTAIN: i64 = 100;
/// `DEFAULT_WEIGHT`, an entry's pull in its inclusion group's roll.
pub(super) const DEFAULT_WEIGHT: i64 = 100;

/// Which selection a book came from. The activation pass always weighs chat
/// lore first and persona lore second, then orders character and global lore
/// by `world_info_character_strategy`, as `getSortedEntries` does.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub enum Group {
    /// The book the chat names in its metadata.
    Chat,
    /// The active persona's lorebook.
    Persona,
    /// The book the card links and the one it carries.
    Character,
    /// The user's global selection.
    Global,
}

/// What an entry's secondary keys decide, `world_info_logic`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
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
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize)]
pub enum Role {
    #[default]
    System,
    User,
    Assistant,
}

/// Where an active entry belongs in the prompt, `world_info_position`.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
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
    /// `outlet`: wherever the named outlet sits. An entry that names no outlet
    /// is left out of the prompt, as `checkWorldInfo`'s `outletName` branch
    /// has it.
    Outlet(String),
}

/// A text outside the chat that an entry may scan, the `match*` flags of
/// `WIGlobalScanData`. `WorldInfoBuffer.get` appends the ones an entry names
/// in the order they are listed here.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize)]
pub enum Source {
    /// `matchPersonaDescription`.
    PersonaDescription,
    /// `matchCharacterDescription`.
    CharacterDescription,
    /// `matchCharacterPersonality`.
    CharacterPersonality,
    /// `matchCharacterDepthPrompt`.
    CharacterDepthPrompt,
    /// `matchScenario`.
    Scenario,
    /// `matchCreatorNotes`.
    CreatorNotes,
}

/// `characterFilter`: which characters an entry is for, or which it is not.
/// `convertCharacterBook` reads none, so only a world file carries one.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
pub struct CharacterFilter {
    /// The card file names the filter names, as `getCharaFilename` gives them.
    pub names: Vec<String>,
    /// The tag ids the filter names.
    pub tags: Vec<String>,
    /// Whether the names and the tags are the ones to leave out rather than
    /// the ones to keep (`isExclude`).
    pub is_exclude: bool,
}

/// One lorebook entry.
#[derive(Clone, Debug, PartialEq, Serialize)]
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
    /// take the global setting. A depth of zero scans nothing at all, not even
    /// the sources of [`Entry::sources`] or the recursion buffer.
    pub scan_depth: Option<usize>,
    /// `caseSensitive`, or `None` to take the global setting.
    pub case_sensitive: Option<bool>,
    /// `matchWholeWords`, or `None` to take the global setting.
    pub match_whole_words: Option<bool>,
    /// `useGroupScoring`, or `None` to take the global setting.
    pub use_group_scoring: Option<bool>,
    /// The texts outside the chat the entry scans along with the messages.
    pub sources: Vec<Source>,
    /// `probability`: the percentage chance the entry activates at, weighed
    /// only when [`Entry::use_probability`] is set.
    pub probability: i64,
    /// `useProbability`.
    pub use_probability: bool,
    /// `group`: the inclusion groups the entry is in, comma separated, which
    /// [`Entry::groups`] splits. Held as written because `checkWorldInfo`
    /// compares the whole field against one group's name in one place.
    pub group: String,
    /// `groupOverride`: whether the entry wins its group over the roll.
    pub group_override: bool,
    /// `groupWeight`: the entry's pull in its group's roll.
    pub group_weight: i64,
    /// `preventRecursion`: whether the entry's content stays out of the
    /// recursion buffer, so that it activates nothing.
    pub prevent_recursion: bool,
    /// `excludeRecursion`: whether a recursion pass may activate the entry.
    pub exclude_recursion: bool,
    /// `delayUntilRecursion`: which recursion level may first activate the
    /// entry, or zero when any pass may. `true` in the file stands for level
    /// one.
    pub delay_until_recursion: usize,
    /// `sticky`: for how many messages the entry stays active once it has
    /// activated, or zero for no timer.
    pub sticky: usize,
    /// `cooldown`: for how many messages the entry cannot activate again once
    /// it has activated, or zero for no timer.
    pub cooldown: usize,
    /// `delay`: how long the chat has to be before the entry may activate, in
    /// messages, or zero for no timer.
    pub delay: usize,
    pub character_filter: Option<CharacterFilter>,
    /// `triggers`: the generation types that may activate the entry, or empty
    /// for all of them.
    pub triggers: Vec<String>,
    /// `vectorized`: whether a vector search may activate the entry, besides
    /// its keys.
    pub vectorized: bool,
    /// `automationId`: the name of the quick replies that run when the entry
    /// activates, empty for none.
    pub automation_id: String,
}

impl Default for Entry {
    /// The defaults of `newWorldInfoEntryDefinition`, which is what a field a
    /// book leaves out falls back to.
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
            use_group_scoring: None,
            sources: Vec::new(),
            probability: CERTAIN,
            use_probability: true,
            group: String::new(),
            group_override: false,
            group_weight: DEFAULT_WEIGHT,
            prevent_recursion: false,
            exclude_recursion: false,
            delay_until_recursion: 0,
            sticky: 0,
            cooldown: 0,
            delay: 0,
            character_filter: None,
            triggers: Vec::new(),
            vectorized: false,
            automation_id: String::new(),
        }
    }
}

impl Entry {
    /// The inclusion groups the entry is in, as `filterByInclusionGroups`
    /// splits `group` on `/,\s*/`: a comma and the space that follows it, so
    /// that a space before a comma stays part of the name.
    pub fn groups(&self) -> Vec<&str> {
        let mut out = Vec::new();
        let mut rest = self.group.as_str();
        while let Some((name, after)) = rest.split_once(',') {
            out.push(name);
            rest = after.trim_start();
        }
        out.push(rest);
        out.retain(|name| !name.is_empty());
        out
    }

    /// Whether this entry activates unconditionally on every turn of a chat, so
    /// placing it inside the cached system prompt cannot cause prefix misses.
    pub fn is_static(&self) -> bool {
        self.constant
            && self.delay == 0
            && self.cooldown == 0
            && self.delay_until_recursion == 0
            && (!self.use_probability || self.probability >= CERTAIN)
            && self.triggers.is_empty()
            && self.group.is_empty()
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
            Some(Value::Object(items)) => items
                .iter()
                .enumerate()
                .filter_map(|(index, (key, value))| {
                    let item = value.as_object()?;
                    let uid = fields::whole(item.get("uid"))
                        .or_else(|| key.parse().ok())
                        .unwrap_or_else(|| fields::at(index));
                    Some(fields::entry(uid, item))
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
        let named = fields::text(raw.get("name")).filter(|name| !name.is_empty());
        let items: Vec<&Value> = match raw.get("entries") {
            Some(Value::Array(items)) => items.iter().collect(),
            Some(Value::Object(items)) => items.values().collect(),
            _ => Vec::new(),
        };
        let entries = items
            .into_iter()
            .enumerate()
            .filter_map(|(index, item)| {
                let item = fields::from_spec(item.as_object()?, index);
                let uid = fields::whole(item.get("uid")).unwrap_or(0);
                Some(fields::entry(uid, &item))
            })
            .collect();
        Self {
            name: named.unwrap_or_else(|| card_name.to_owned()),
            group,
            entries,
        }
    }
}
