//! The fields of something the assistant changes, by kind and default: what
//! the model is told it may write, the value each holds, which ones a proposal
//! changes, and the values to write once the user keeps them.

use serde_json::{Map, Value, json};

use super::change::Field;
use super::tools::Refusal;
use crate::api::error::{Code, Error};

/// What a field holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Text,
    Texts,
    Flag,
    Whole,
    Wholes,
    Number,
}

/// The value a field holds when a stored file omits it or a new item starts.
#[derive(Clone, Copy, Debug)]
pub(super) enum DefaultVal {
    Empty,
    Text(&'static str),
    Flag(bool),
    Whole(i64),
    Wholes(&'static [i64]),
    Number(f64),
}

/// One field of a target area, with its kind, default, and allowed values.
#[derive(Clone, Copy, Debug)]
pub(super) struct FieldSpec {
    pub key: &'static str,
    pub kind: Kind,
    pub default: DefaultVal,
    pub description: &'static str,
    pub choices: Option<&'static [&'static str]>,
    pub allowed: Option<&'static [i64]>,
}

/// The fields of one kind of thing, by key, as the file holds them.
pub(super) type Spec = &'static [FieldSpec];

impl FieldSpec {
    pub(super) const fn new(key: &'static str, kind: Kind) -> Self {
        Self {
            key,
            kind,
            default: DefaultVal::Empty,
            description: "",
            choices: None,
            allowed: None,
        }
    }

    pub(super) const fn default_text(mut self, value: &'static str) -> Self {
        self.default = DefaultVal::Text(value);
        self
    }

    pub(super) const fn default_flag(mut self, value: bool) -> Self {
        self.default = DefaultVal::Flag(value);
        self
    }

    pub(super) const fn default_whole(mut self, value: i64) -> Self {
        self.default = DefaultVal::Whole(value);
        self
    }

    pub(super) const fn default_wholes(mut self, value: &'static [i64]) -> Self {
        self.default = DefaultVal::Wholes(value);
        self
    }

    pub(super) const fn default_number(mut self, value: f64) -> Self {
        self.default = DefaultVal::Number(value);
        self
    }

    pub(super) const fn description(mut self, description: &'static str) -> Self {
        self.description = description;
        self
    }

    pub(super) const fn choices(mut self, choices: &'static [&'static str]) -> Self {
        self.choices = Some(choices);
        self
    }

    pub(super) const fn allowed(mut self, allowed: &'static [i64]) -> Self {
        self.allowed = Some(allowed);
        self
    }

    pub(super) fn default_value(self) -> Value {
        match self.default {
            DefaultVal::Empty => self.kind.empty(),
            DefaultVal::Text(text) => json!(text),
            DefaultVal::Flag(flag) => json!(flag),
            DefaultVal::Whole(whole) => json!(whole),
            DefaultVal::Wholes(wholes) => json!(wholes),
            DefaultVal::Number(number) => json!(number),
        }
    }

    /// `value` as this field holds it, or its default when missing or wrong type.
    pub(super) fn normal(self, value: Option<&Value>) -> Value {
        match value {
            Some(value) if self.kind.fits(value) => value.clone(),
            _ => self.default_value(),
        }
    }

    fn schema(self) -> Value {
        let mut schema = self.kind.schema();
        if let Some(obj) = schema.as_object_mut() {
            if !self.description.is_empty() {
                obj.insert("description".to_owned(), json!(self.description));
            }
            if let Some(choices) = self.choices {
                obj.insert("enum".to_owned(), json!(choices));
            }
            if let Some(allowed) = self.allowed {
                match self.kind {
                    Kind::Whole => {
                        obj.insert("enum".to_owned(), json!(allowed));
                    }
                    Kind::Wholes => {
                        if let Some(items) = obj.get_mut("items").and_then(Value::as_object_mut) {
                            items.insert("enum".to_owned(), json!(allowed));
                        }
                    }
                    _ => {}
                }
            }
        }
        schema
    }

    fn validate(self, value: &Value) -> Result<(), String> {
        if !self.kind.fits(value) {
            return Err(format!("{} is {}", self.key, self.kind.named()));
        }
        if let Some(choices) = self.choices
            && let Some(given) = value.as_str()
            && !choices.contains(&given)
        {
            return Err(format!(
                "{} must be one of: {}",
                self.key,
                choices.join(", ")
            ));
        }
        if let Some(allowed) = self.allowed {
            match self.kind {
                Kind::Whole => {
                    let valid = value.as_i64().is_some_and(|n| allowed.contains(&n));
                    if !valid {
                        return Err(format!("{} must be one of {:?}", self.key, allowed));
                    }
                }
                Kind::Wholes => {
                    let valid = value.as_array().is_some_and(|items| {
                        items
                            .iter()
                            .all(|item| item.as_i64().is_some_and(|n| allowed.contains(&n)))
                    });
                    if !valid {
                        return Err(format!("{} entries must be in {:?}", self.key, allowed));
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}

pub(super) const fn text(key: &'static str) -> FieldSpec {
    FieldSpec::new(key, Kind::Text)
}

pub(super) const fn texts(key: &'static str) -> FieldSpec {
    FieldSpec::new(key, Kind::Texts)
}

pub(super) const fn flag(key: &'static str) -> FieldSpec {
    FieldSpec::new(key, Kind::Flag)
}

pub(super) const fn whole(key: &'static str) -> FieldSpec {
    FieldSpec::new(key, Kind::Whole)
}

pub(super) const fn wholes(key: &'static str) -> FieldSpec {
    FieldSpec::new(key, Kind::Wholes)
}

pub(super) const fn number(key: &'static str) -> FieldSpec {
    FieldSpec::new(key, Kind::Number)
}

impl Kind {
    fn schema(self) -> Value {
        match self {
            Self::Text => json!({"type": "string"}),
            Self::Texts => json!({"type": "array", "items": {"type": "string"}}),
            Self::Flag => json!({"type": "boolean"}),
            Self::Whole => json!({"type": "integer"}),
            Self::Wholes => json!({"type": "array", "items": {"type": "integer"}}),
            Self::Number => json!({"type": "number"}),
        }
    }

    fn fits(self, value: &Value) -> bool {
        match self {
            Self::Text => value.is_string(),
            Self::Texts => value
                .as_array()
                .is_some_and(|items| items.iter().all(Value::is_string)),
            Self::Flag => value.is_boolean(),
            Self::Whole => value.is_i64() || value.is_u64(),
            Self::Wholes => value
                .as_array()
                .is_some_and(|items| items.iter().all(|item| item.is_i64() || item.is_u64())),
            Self::Number => value.is_number(),
        }
    }

    /// What a field holds when the file holds nothing of this kind there.
    fn empty(self) -> Value {
        match self {
            Self::Text => json!(""),
            Self::Texts | Self::Wholes => json!([]),
            Self::Flag => json!(false),
            Self::Whole => json!(0),
            Self::Number => json!(0.0),
        }
    }

    fn named(self) -> &'static str {
        match self {
            Self::Text => "a text",
            Self::Texts => "a list of texts",
            Self::Flag => "true or false",
            Self::Whole => "a whole number",
            Self::Wholes => "a list of whole numbers",
            Self::Number => "a number",
        }
    }
}

fn spec_of(spec: Spec, key: &str) -> Option<FieldSpec> {
    spec.iter().find(|field| field.key == key).copied()
}

/// The JSON Schema properties the model may write.
pub(super) fn properties(spec: Spec) -> Value {
    let properties: Map<String, Value> = spec
        .iter()
        .map(|field| (field.key.to_owned(), field.schema()))
        .collect();
    json!({"type": "object", "properties": properties, "additionalProperties": false})
}

/// Every field of `held`, each normalized against its spec default.
pub(super) fn view(spec: Spec, held: &Map<String, Value>) -> Map<String, Value> {
    spec.iter()
        .map(|field| (field.key.to_owned(), field.normal(held.get(field.key))))
        .collect()
}

/// Whether two values are the same, a number by its value: JavaScript writes
/// `1.0` as `1`, so a file and the model can spell one number two ways.
fn same(one: &Value, other: &Value) -> bool {
    match (one.as_f64(), other.as_f64()) {
        (Some(one), Some(other)) => one == other,
        _ => one == other,
    }
}

/// The fields of `given` that change `held`, each with what it held. A new
/// thing (`held` of `None`) compares against each field's template default so
/// explicit overrides of non-zero defaults are kept.
pub(super) fn proposed(
    spec: Spec,
    held: Option<&Map<String, Value>>,
    given: &Map<String, Value>,
) -> Result<Vec<Field>, Refusal> {
    let mut fields = Vec::new();
    for (key, after) in given {
        let field =
            spec_of(spec, key).ok_or_else(|| Refusal(format!("there is no field {key:?}")))?;
        field.validate(after).map_err(Refusal)?;
        let before = field.normal(held.and_then(|held| held.get(key)));
        if !same(after, &before) {
            fields.push(Field {
                key: key.clone(),
                before,
                after: after.clone(),
            });
        }
    }
    if fields.is_empty() {
        return Err(Refusal::from(
            "the proposal changes nothing: every field it gives holds that already",
        ));
    }
    Ok(fields)
}

/// Existing list items dropped by `fields`, keyed by field name.
pub(super) fn removed_list_items(fields: &[Field]) -> Vec<(String, usize)> {
    let mut removed = Vec::new();
    for field in fields {
        let (Some(before), Some(after)) = (field.before.as_array(), field.after.as_array()) else {
            continue;
        };
        let dropped = before
            .iter()
            .filter(|item| !after.iter().any(|kept| same(item, kept)))
            .count();
        if dropped > 0 {
            removed.push((field.key.clone(), dropped));
        }
    }
    removed
}

/// The values to write for `fields`. Each must still hold the `before` it
/// carries in `held`, so that a proposal never undoes a later edit; a new
/// thing (`held` of `None`) has nothing to check.
pub(super) fn chosen(
    spec: Spec,
    held: Option<&Map<String, Value>>,
    fields: &[Field],
) -> Result<Map<String, Value>, Error> {
    let mut afters = Map::new();
    for field in fields {
        let def = spec_of(spec, &field.key).ok_or_else(|| {
            Error::new(
                Code::BadRequest,
                format!("there is no field {:?}", field.key),
            )
        })?;
        def.validate(&field.after)
            .map_err(|reason| Error::new(Code::BadRequest, reason))?;
        if let Some(held) = held
            && !same(&def.normal(held.get(&field.key)), &field.before)
        {
            return Err(Error::new(
                Code::Conflict,
                format!(
                    "{} changed since the proposal: ask the assistant again",
                    field.key
                ),
            ));
        }
        afters.insert(field.key.clone(), field.after.clone());
    }
    Ok(afters)
}

/// A random version 4 UUID, the id SillyTavern gives a new regex script or
/// prompt.
pub(super) fn fresh_id() -> String {
    let mut bytes = [0_u8; 16];
    getrandom::getrandom(&mut bytes).expect("the system has a random source");
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}
