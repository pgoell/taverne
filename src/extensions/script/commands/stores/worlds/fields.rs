//! The fields of one lorebook entry, as SillyTavern's
//! `newWorldInfoEntryDefinition` names them with their types and defaults
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/world-info.js#L4082>).
//!
//! The entry commands work on the file's own JSON rather than on
//! [`crate::prompt::world_info::book::Entry`], so that a key taverne does not
//! read survives a write, which is what lets SillyTavern and taverne edit the
//! same book. This table is what tells them a field's type, which decides how
//! the text a script writes is read: `/setentryfield` writes a list for an
//! array, a flag for a boolean and a number for a number.

use serde_json::{Value, json};

use crate::extensions::script::commands::is_on;

/// What a field holds, the `type` of `newWorldInfoEntryDefinition`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Kind {
    Text,
    Number,
    /// A number that may be unset, `number?`, whose default is null.
    MaybeNumber,
    Flag,
    /// A flag that may be unset, `boolean?`.
    MaybeFlag,
    /// A comma-separated list, which `parseStringArray` reads.
    List,
}

/// One field of an entry: its name, what it holds, and what it is when the
/// file leaves it out.
pub(super) struct Field {
    pub(super) name: &'static str,
    pub(super) kind: Kind,
}

impl Field {
    /// The value the field takes when the entry does not hold it, the
    /// `default` of `newWorldInfoEntryDefinition`.
    pub(super) fn default(&self) -> Value {
        match (self.name, self.kind) {
            ("selective", _) => Value::Bool(true),
            ("useProbability", _) => Value::Bool(true),
            ("order", _) => Value::from(100),
            ("probability", _) => Value::from(100),
            ("depth", _) => Value::from(DEPTH),
            ("groupWeight", _) => Value::from(WEIGHT),
            (_, Kind::Text) => Value::from(""),
            (_, Kind::Number) => Value::from(0),
            (_, Kind::Flag) => Value::Bool(false),
            (_, Kind::MaybeNumber | Kind::MaybeFlag) => Value::Null,
            (_, Kind::List) => json!([]),
        }
    }

    /// The value the text a script wrote stands for, read as the field's own
    /// type. `held` is what the entry holds now, which is what SillyTavern's
    /// `typeof entry[field]` branches on, so a field a hand-written file gave
    /// another type keeps being read as that type.
    pub(super) fn written(&self, value: &str, held: Option<&Value>) -> Value {
        if matches!(self.kind, Kind::MaybeNumber | Kind::MaybeFlag) && is_cleared(value) {
            return Value::Null;
        }
        match held {
            Some(Value::Array(_)) => list(value),
            Some(Value::Bool(_)) => Value::Bool(is_on(value)),
            Some(Value::Number(_)) => number(value),
            Some(_) => self.read(value),
            None => self.read(value),
        }
    }

    fn read(&self, value: &str) -> Value {
        match self.kind {
            Kind::List => list(value),
            Kind::Flag | Kind::MaybeFlag => Value::Bool(is_on(value)),
            Kind::Number | Kind::MaybeNumber => number(value),
            Kind::Text => Value::from(value),
        }
    }
}

fn is_cleared(value: &str) -> bool {
    let trimmed = value.trim();
    trimmed.is_empty() || trimmed.eq_ignore_ascii_case("null")
}

/// `DEFAULT_DEPTH` of SillyTavern's `public/scripts/world-info.js`.
const DEPTH: i64 = 4;
/// `DEFAULT_WEIGHT`.
const WEIGHT: i64 = 100;

/// The field `name` names, or `None` when the definition holds no such field,
/// which is what `Object.hasOwn(newWorldInfoEntryDefinition, field)` asks.
pub(super) fn field(name: &str) -> Option<&'static Field> {
    FIELDS.iter().find(|field| field.name == name)
}

/// A comma-separated list, `parseStringArray`: each part trimmed, the empty
/// ones left out.
pub(super) fn list(value: &str) -> Value {
    Value::Array(
        value
            .split(',')
            .map(|part| part.trim())
            .filter(|part| !part.is_empty())
            .map(Value::from)
            .collect(),
    )
}

/// JavaScript's `Number(value)` as a JSON number, with zero for text that is
/// no number, which is what `NaN` serialises to. A whole number is written
/// whole, as `JSON.stringify` writes it, so that a field SillyTavern wrote as
/// `100` does not come back as `100.0`.
fn number(value: &str) -> Value {
    let Some(read) = crate::extensions::script::run::value::number(value) else {
        return Value::from(0);
    };
    if read.fract() == 0.0
        && let Ok(whole) = format!("{read:.0}").parse::<i64>()
    {
        return Value::from(whole);
    }
    serde_json::Number::from_f64(read).map_or(Value::from(0), Value::Number)
}

/// The template a new entry starts from, `newWorldInfoEntryTemplate`: every
/// field the definition holds that is not one of the three the character
/// filter spells out.
pub(super) fn template(uid: i64) -> Value {
    let mut held = serde_json::Map::new();
    held.insert("uid".to_owned(), Value::from(uid));
    for field in FIELDS {
        if !FILTER.contains(&field.name) {
            held.insert(field.name.to_owned(), field.default());
        }
    }
    Value::Object(held)
}

/// The three fields that stand for parts of `characterFilter`, which
/// `excludeFromTemplate` keeps out of a new entry.
pub(super) const FILTER: [&str; 3] = [
    "characterFilterNames",
    "characterFilterTags",
    "characterFilterExclude",
];

/// Every field of an entry, in the order `newWorldInfoEntryDefinition` lists
/// them.
pub(super) const FIELDS: &[Field] = &[
    of("key", Kind::List),
    of("keysecondary", Kind::List),
    of("comment", Kind::Text),
    of("content", Kind::Text),
    of("constant", Kind::Flag),
    of("vectorized", Kind::Flag),
    of("selective", Kind::Flag),
    of("selectiveLogic", Kind::Number),
    of("addMemo", Kind::Flag),
    of("order", Kind::Number),
    of("position", Kind::Number),
    of("disable", Kind::Flag),
    of("ignoreBudget", Kind::Flag),
    of("excludeRecursion", Kind::Flag),
    of("preventRecursion", Kind::Flag),
    of("matchPersonaDescription", Kind::Flag),
    of("matchCharacterDescription", Kind::Flag),
    of("matchCharacterPersonality", Kind::Flag),
    of("matchCharacterDepthPrompt", Kind::Flag),
    of("matchScenario", Kind::Flag),
    of("matchCreatorNotes", Kind::Flag),
    of("delayUntilRecursion", Kind::Number),
    of("probability", Kind::Number),
    of("useProbability", Kind::Flag),
    of("depth", Kind::Number),
    of("outletName", Kind::Text),
    of("group", Kind::Text),
    of("groupOverride", Kind::Flag),
    of("groupWeight", Kind::Number),
    of("scanDepth", Kind::MaybeNumber),
    of("caseSensitive", Kind::MaybeFlag),
    of("matchWholeWords", Kind::MaybeFlag),
    of("useGroupScoring", Kind::MaybeFlag),
    of("automationId", Kind::Text),
    of("role", Kind::Number),
    of("sticky", Kind::MaybeNumber),
    of("cooldown", Kind::MaybeNumber),
    of("delay", Kind::MaybeNumber),
    of("characterFilterNames", Kind::List),
    of("characterFilterTags", Kind::List),
    of("characterFilterExclude", Kind::Flag),
    of("triggers", Kind::List),
];

const fn of(name: &'static str, kind: Kind) -> Field {
    Field { name, kind }
}
