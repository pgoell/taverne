//! Reading one lorebook entry's fields out of JSON, by the names and defaults
//! of SillyTavern's `newWorldInfoEntryDefinition` and `convertCharacterBook`
//! (<https://github.com/SillyTavern/SillyTavern/blob/release/public/scripts/world-info.js>).
//!
//! A field of the wrong type counts as left out, so a hand-written file reads
//! as far as it can rather than not at all.

use serde_json::{Map, Value};

use super::book::{CharacterFilter, DEFAULT_DEPTH, Entry, Logic, Place, Role, Source};

/// The `match*` flag each [`Source`] is named by, in the order
/// `WorldInfoBuffer.get` appends them.
const SOURCES: [(&str, Source); 6] = [
    ("matchPersonaDescription", Source::PersonaDescription),
    ("matchCharacterDescription", Source::CharacterDescription),
    ("matchCharacterPersonality", Source::CharacterPersonality),
    ("matchCharacterDepthPrompt", Source::CharacterDepthPrompt),
    ("matchScenario", Source::Scenario),
    ("matchCreatorNotes", Source::CreatorNotes),
];

/// The spec's own names that `convertCharacterBook` renames.
const RENAMED: [(&str, &str); 3] = [
    ("keys", "key"),
    ("secondary_keys", "keysecondary"),
    ("insertion_order", "order"),
];

/// The `extensions` keys `convertCharacterBook` reads, each under the world
/// file's name for the same field.
const FROM_EXTENSIONS: [(&str, &str); 30] = [
    ("position", "position"),
    ("depth", "depth"),
    ("role", "role"),
    ("selectiveLogic", "selectiveLogic"),
    ("scan_depth", "scanDepth"),
    ("case_sensitive", "caseSensitive"),
    ("match_whole_words", "matchWholeWords"),
    ("use_group_scoring", "useGroupScoring"),
    ("probability", "probability"),
    ("useProbability", "useProbability"),
    ("group", "group"),
    ("group_override", "groupOverride"),
    ("group_weight", "groupWeight"),
    ("outlet_name", "outletName"),
    ("exclude_recursion", "excludeRecursion"),
    ("prevent_recursion", "preventRecursion"),
    ("delay_until_recursion", "delayUntilRecursion"),
    ("sticky", "sticky"),
    ("cooldown", "cooldown"),
    ("delay", "delay"),
    ("ignore_budget", "ignoreBudget"),
    ("triggers", "triggers"),
    ("vectorized", "vectorized"),
    ("automation_id", "automationId"),
    ("match_persona_description", "matchPersonaDescription"),
    ("match_character_description", "matchCharacterDescription"),
    ("match_character_personality", "matchCharacterPersonality"),
    ("match_character_depth_prompt", "matchCharacterDepthPrompt"),
    ("match_scenario", "matchScenario"),
    ("match_creator_notes", "matchCreatorNotes"),
];

pub(super) fn entry(uid: i64, item: &Map<String, Value>) -> Entry {
    let base = Entry::default();
    Entry {
        uid,
        keys: list(item.get("key")),
        secondary_keys: list(item.get("keysecondary")),
        title: text(item.get("comment")).unwrap_or_default(),
        content: text(item.get("content")).unwrap_or_default(),
        constant: flag(item.get("constant")).unwrap_or(base.constant),
        selective: flag(item.get("selective")).unwrap_or(base.selective),
        logic: logic(item.get("selectiveLogic")),
        order: whole(item.get("order")).unwrap_or(base.order),
        place: place(item),
        disabled: flag(item.get("disable")).unwrap_or(base.disabled),
        ignore_budget: flag(item.get("ignoreBudget")).unwrap_or(base.ignore_budget),
        scan_depth: count(item.get("scanDepth")),
        case_sensitive: flag(item.get("caseSensitive")),
        match_whole_words: flag(item.get("matchWholeWords")),
        use_group_scoring: flag(item.get("useGroupScoring")),
        sources: sources(item),
        probability: whole(item.get("probability")).unwrap_or(base.probability),
        use_probability: flag(item.get("useProbability")).unwrap_or(base.use_probability),
        group: text(item.get("group")).unwrap_or_default(),
        group_override: flag(item.get("groupOverride")).unwrap_or(base.group_override),
        group_weight: whole(item.get("groupWeight")).unwrap_or(base.group_weight),
        prevent_recursion: flag(item.get("preventRecursion")).unwrap_or(base.prevent_recursion),
        exclude_recursion: flag(item.get("excludeRecursion")).unwrap_or(base.exclude_recursion),
        delay_until_recursion: level(item.get("delayUntilRecursion")),
        sticky: messages(item.get("sticky")),
        cooldown: messages(item.get("cooldown")),
        delay: messages(item.get("delay")),
        character_filter: character_filter(item.get("characterFilter")),
        triggers: list(item.get("triggers")),
        vectorized: flag(item.get("vectorized")).unwrap_or(base.vectorized),
        automation_id: text(item.get("automationId")).unwrap_or_default(),
    }
}

/// The V2 entry under the world file's own names, as `convertCharacterBook`
/// maps it: the spec's names renamed, `enabled` turned into `disable`, the
/// `position` string turned into a number, and the `extensions` keys over the
/// rest.
pub(super) fn from_spec(item: &Map<String, Value>, index: usize) -> Map<String, Value> {
    let mut out = item.clone();
    for (from, to) in RENAMED {
        if let Some(value) = item.get(from) {
            out.insert(to.to_owned(), value.clone());
        }
    }
    let before = text(item.get("position")).as_deref() == Some("before_char");
    let title = text(item.get("name"))
        .filter(|name| !name.is_empty())
        .or_else(|| text(item.get("comment")))
        .unwrap_or_default();
    out.insert("comment".to_owned(), title.into());
    out.insert(
        "uid".to_owned(),
        whole(item.get("id")).unwrap_or_else(|| at(index)).into(),
    );
    let enabled = flag(item.get("enabled"))
        .unwrap_or_else(|| whole(item.get("enabled")).is_some_and(|value| value != 0));
    out.insert("disable".to_owned(), (!enabled).into());
    out.insert("position".to_owned(), i64::from(!before).into());
    if let Some(case_sensitive) = item.get("case_sensitive").filter(|value| !value.is_null()) {
        out.insert("caseSensitive".to_owned(), case_sensitive.clone());
    }
    if let Some(extensions) = item.get("extensions").and_then(Value::as_object) {
        for (from, to) in FROM_EXTENSIONS {
            if let Some(value) = extensions.get(from).filter(|value| !value.is_null()) {
                out.insert(to.to_owned(), value.clone());
            }
        }
    }
    out
}

fn sources(item: &Map<String, Value>) -> Vec<Source> {
    SOURCES
        .into_iter()
        .filter(|(name, _)| flag(item.get(*name)) == Some(true))
        .map(|(_, source)| source)
        .collect()
}

/// The character filter, which only a world file carries: the spec has no
/// field for one and `convertCharacterBook` reads none.
fn character_filter(value: Option<&Value>) -> Option<CharacterFilter> {
    let fields = value?.as_object()?;
    Some(CharacterFilter {
        names: list(fields.get("names")),
        tags: list(fields.get("tags")),
        is_exclude: flag(fields.get("isExclude")).unwrap_or_default(),
    })
}

fn place(item: &Map<String, Value>) -> Place {
    match whole(item.get("position")).unwrap_or(0) {
        1 => Place::After,
        2 => Place::AnTop,
        3 => Place::AnBottom,
        4 => Place::AtDepth {
            depth: count(item.get("depth")).unwrap_or(DEFAULT_DEPTH),
            role: role(item.get("role")),
        },
        5 => Place::EmTop,
        6 => Place::EmBottom,
        7 => Place::Outlet(text(item.get("outletName")).unwrap_or_default()),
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

pub(super) fn at(index: usize) -> i64 {
    i64::try_from(index).unwrap_or_default()
}

pub(super) fn text(value: Option<&Value>) -> Option<String> {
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

pub(super) fn whole(value: Option<&Value>) -> Option<i64> {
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

/// A timer's length in messages, zero when it is switched off. Both `null` and
/// `0` read as off, which is what `checkWorldInfo`'s truthiness tests come to.
fn messages(value: Option<&Value>) -> usize {
    count(value).unwrap_or_default()
}

/// The recursion level a `delayUntilRecursion` field names. `true` stands for
/// level one, as `checkWorldInfo`'s `=== true ? 1 : value` has it.
fn level(value: Option<&Value>) -> usize {
    match flag(value) {
        Some(true) => 1,
        Some(false) => 0,
        None => messages(value),
    }
}
