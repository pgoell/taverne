use serde_json::Value as Json;

use crate::extensions::script::commands::{Act, Arg, Call, Command, Kind, is_off};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::{self, Value};

/// Operations on a list or a dictionary, which SillyTavern carries as the JSON
/// text a variable holds.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["len", "length"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(length),
    },
    Command {
        names: &["sort"],
        shape: Shape::WHOLE,
        named: &[Arg::text("keysort").of(Kind::Bool)],
        act: Act::Now(sort),
    },
    Command {
        names: &["array-wrap", "list-wrap"],
        shape: Shape::WHOLE,
        named: &[Arg::text("stringify").of(Kind::Bool)],
        act: Act::Now(wrap),
    },
    Command {
        names: &["array-unwrap", "list-unwrap"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(unwrap),
    },
];

/// `/len value`: how long a string is, how many items a list has, or how many
/// keys a dictionary has.
fn length(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let text = call.text();
    let found = match serde_json::from_str::<Json>(&text) {
        Ok(Json::Array(items)) => items.len(),
        Ok(Json::Object(fields)) => fields.len(),
        Ok(Json::Number(held)) => held.to_string().chars().count(),
        Ok(Json::String(held)) => held.chars().count(),
        Ok(Json::Bool(_) | Json::Null) => 0,
        Err(_) => text.chars().count(),
    };
    Ok(Value::Text(found.to_string()))
}

/// `/sort list`: a list sorted by value, or a dictionary's keys, sorted by
/// key unless `keysort=false` asks for the values.
fn sort(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let text = call.text();
    let Ok(held) = serde_json::from_str::<Json>(&text) else {
        return Ok(Value::Text(text));
    };
    let sorted = match held {
        Json::Array(mut items) => {
            items.sort_by(order);
            Json::Array(items)
        }
        Json::Object(fields) => {
            let by_value = call
                .named
                .text("keysort")
                .is_some_and(|given| is_off(&given));
            let mut keys: Vec<&String> = fields.keys().collect();
            if by_value {
                keys.sort_by(|left, right| order(&fields[*left], &fields[*right]));
            } else {
                keys.sort_by(|left, right| text_order(left, right));
            }
            Json::Array(
                keys.into_iter()
                    .map(|key| Json::String(key.clone()))
                    .collect(),
            )
        }
        other => other,
    };
    Ok(Value::Text(sorted.to_string()))
}

/// `/array-wrap value`: the value as a one-item list, or the list it already
/// is. `stringify=false` keeps a number, a boolean or a null as JSON holds it.
fn wrap(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    if call.unnamed.iter().any(|part| part.as_closure().is_some()) {
        return Err(Error::refused(
            "closures are not supported as unnamed arguments for /array-wrap; did you forget to call the closure with parentheses?",
        ));
    }
    let text = call.text();
    if text.is_empty() {
        return Ok(Value::Text("[]".to_owned()));
    }
    let Ok(held) = serde_json::from_str::<Json>(&text) else {
        return Ok(Value::Text(
            Json::Array(vec![Json::String(text)]).to_string(),
        ));
    };
    let wrapped = match held {
        Json::Array(_) => return Ok(Value::Text(text)),
        Json::Object(_) => held,
        primitive
            if call
                .named
                .text("stringify")
                .is_some_and(|given| is_off(&given)) =>
        {
            primitive
        }
        _ => Json::String(text),
    };
    Ok(Value::Text(Json::Array(vec![wrapped]).to_string()))
}

/// `/array-unwrap list`: the first item of the list, or the value itself when
/// it is no list.
fn unwrap(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    if call.unnamed.iter().any(|part| part.as_closure().is_some()) {
        return Err(Error::refused(
            "closures are not supported as unnamed arguments for /array-unwrap; did you forget to call the closure with parentheses?",
        ));
    }
    let text = call.text();
    let Ok(Json::Array(items)) = serde_json::from_str::<Json>(&text) else {
        return Ok(Value::Text(text));
    };
    Ok(Value::Text(match items.first() {
        None | Some(Json::Null) => String::new(),
        Some(found) => value::from_json(found),
    }))
}

/// SillyTavern's `customSortComparitor`, which compares two values of
/// different types by the names of their types instead.
fn order(left: &Json, right: &Json) -> std::cmp::Ordering {
    if kind(left) != kind(right) {
        return text_order(kind(left), kind(right));
    }
    match (left, right) {
        (Json::Number(left), Json::Number(right)) => {
            let (left, right) = (
                left.as_f64().unwrap_or_default(),
                right.as_f64().unwrap_or_default(),
            );
            left.total_cmp(&right)
        }
        _ => text_order(&value::from_json(left), &value::from_json(right)),
    }
}

/// JavaScript's `>` and `<` on two strings, which compare their UTF-16 code
/// units.
fn text_order(left: &str, right: &str) -> std::cmp::Ordering {
    left.encode_utf16().cmp(right.encode_utf16())
}

/// The name JavaScript's `typeof` gives a value, which is what the comparison
/// falls back to for two values of different types.
fn kind(value: &Json) -> &'static str {
    match value {
        Json::Null => "object",
        Json::Bool(_) => "boolean",
        Json::Number(_) => "number",
        Json::String(_) => "string",
        Json::Array(_) | Json::Object(_) => "object",
    }
}
