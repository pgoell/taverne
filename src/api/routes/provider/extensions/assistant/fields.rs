//! The fields of something the assistant changes, by kind: what the model is
//! told it may write, the value each holds, which ones a proposal changes, and
//! the values to write once the user keeps them.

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

/// The fields of one kind of thing, by key, as the file holds them.
pub(super) type Spec = &'static [(&'static str, Kind)];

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

    /// `value` as a field of this kind holds it, or empty.
    fn normal(self, value: Option<&Value>) -> Value {
        match value {
            Some(value) if self.fits(value) => value.clone(),
            _ => self.empty(),
        }
    }
}

fn kind_of(spec: Spec, key: &str) -> Option<Kind> {
    spec.iter()
        .find(|(name, _)| *name == key)
        .map(|(_, kind)| *kind)
}

/// The JSON Schema properties the model may write.
pub(super) fn properties(spec: Spec) -> Value {
    let properties: Map<String, Value> = spec
        .iter()
        .map(|(key, kind)| ((*key).to_owned(), kind.schema()))
        .collect();
    json!({"type": "object", "properties": properties, "additionalProperties": false})
}

/// Every field of `held`, each as its kind holds it.
pub(super) fn view(spec: Spec, held: &Map<String, Value>) -> Map<String, Value> {
    spec.iter()
        .map(|(key, kind)| ((*key).to_owned(), kind.normal(held.get(*key))))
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
/// thing, `held` of `None`, starts from empty fields.
pub(super) fn proposed(
    spec: Spec,
    held: Option<&Map<String, Value>>,
    given: &Map<String, Value>,
) -> Result<Vec<Field>, Refusal> {
    let mut fields = Vec::new();
    for (key, after) in given {
        let kind =
            kind_of(spec, key).ok_or_else(|| Refusal(format!("there is no field {key:?}")))?;
        if !kind.fits(after) {
            return Err(Refusal(format!("{key} is {}", kind.named())));
        }
        let before = kind.normal(held.and_then(|held| held.get(key)));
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

/// The values to write for `fields`. Each must still hold the `before` it
/// carries in `held`, so that a proposal never undoes a later edit; a new
/// thing, `held` of `None`, has nothing to check.
pub(super) fn chosen(
    spec: Spec,
    held: Option<&Map<String, Value>>,
    fields: &[Field],
) -> Result<Map<String, Value>, Error> {
    let mut afters = Map::new();
    for field in fields {
        let kind = kind_of(spec, &field.key).ok_or_else(|| {
            Error::new(
                Code::BadRequest,
                format!("there is no field {:?}", field.key),
            )
        })?;
        if !kind.fits(&field.after) {
            return Err(Error::new(
                Code::BadRequest,
                format!("{} is {}", field.key, kind.named()),
            ));
        }
        if let Some(held) = held
            && !same(&kind.normal(held.get(&field.key)), &field.before)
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
