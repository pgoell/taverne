use serde_json::Value as Json;

use crate::extensions::script::commands::{Act, Arg, Call, Command, Kind};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::{self, Value};

/// Arithmetic on the arguments, which touches nothing outside the run.
///
/// Every one of these answers text, because SillyTavern's `performOperation`
/// ends in `String(result)`, and answers `0` where the operation would be
/// `NaN`.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["add"],
        shape: Shape::SPLIT,
        named: &[],
        act: Act::Now(|call| series(call, |values| values.iter().sum())),
    },
    Command {
        names: &["sub"],
        shape: Shape::SPLIT,
        named: &[],
        act: Act::Now(|call| series(call, difference)),
    },
    Command {
        names: &["mul"],
        shape: Shape::SPLIT,
        named: &[],
        act: Act::Now(|call| series(call, |values| values.iter().product())),
    },
    Command {
        names: &["div"],
        shape: Shape::SPLIT,
        named: &[],
        act: Act::Now(|call| series(call, divide)),
    },
    Command {
        names: &["mod"],
        shape: Shape::SPLIT,
        named: &[],
        act: Act::Now(|call| series(call, modulo)),
    },
    Command {
        names: &["pow"],
        shape: Shape::SPLIT,
        named: &[],
        act: Act::Now(|call| series(call, power)),
    },
    Command {
        names: &["min"],
        shape: Shape::SPLIT,
        named: &[],
        act: Act::Now(|call| {
            series(call, |values| {
                values.iter().copied().fold(f64::INFINITY, f64::min)
            })
        }),
    },
    Command {
        names: &["max"],
        shape: Shape::SPLIT,
        named: &[],
        act: Act::Now(|call| {
            series(call, |values| {
                values.iter().copied().fold(f64::NEG_INFINITY, f64::max)
            })
        }),
    },
    Command {
        names: &["abs"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(|call| single(call, f64::abs)),
    },
    Command {
        names: &["sqrt"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(|call| single(call, f64::sqrt)),
    },
    Command {
        names: &["round"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(|call| single(call, javascript_round)),
    },
    Command {
        names: &["sin"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(|call| single(call, f64::sin)),
    },
    Command {
        names: &["cos"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(|call| single(call, f64::cos)),
    },
    Command {
        names: &["log"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(|call| single(call, f64::ln)),
    },
    Command {
        names: &["rand"],
        shape: Shape::WHOLE,
        named: &[
            Arg::text("from").of(Kind::Number),
            Arg::text("to").of(Kind::Number),
            Arg::text("round").among(&["round", "ceil", "floor"]),
        ],
        act: Act::Now(rand),
    },
];

/// A command over every value of its unnamed argument.
fn series(call: &mut Call<'_, '_>, operation: fn(&[f64]) -> f64) -> Result<Value, Error> {
    let values = numbers(call);
    if values.is_empty() {
        return Ok(Value::Text("0".to_owned()));
    }
    Ok(Value::Text(written(operation(&values))))
}

/// A command over the first value of its unnamed argument.
fn single(call: &mut Call<'_, '_>, operation: fn(f64) -> f64) -> Result<Value, Error> {
    let values = numbers(call);
    let Some(&first) = values.first() else {
        return Ok(Value::Text("0".to_owned()));
    };
    Ok(Value::Text(written(operation(first))))
}

/// `/rand [to]`, `/rand from=5 to=10`: a number in the range, rounded the way
/// `round=` asks.
fn rand(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let given = call.text();
    let from = call
        .named
        .text("from")
        .and_then(|text| value::number(&text))
        .unwrap_or(0.0);
    let to = call
        .named
        .text("to")
        .and_then(|text| value::number(&text))
        .or_else(|| (!given.is_empty()).then(|| value::number(&given)).flatten())
        .unwrap_or(1.0);
    let drawn = from + fraction() * (to - from);
    let value = match call.named.text("round").as_deref() {
        Some("round") => javascript_round(drawn),
        Some("ceil") => drawn.ceil(),
        Some("floor") => drawn.floor(),
        _ => drawn,
    };
    Ok(Value::Text(written(value)))
}

/// The numbers of the unnamed argument, as SillyTavern's `parseNumericSeries`
/// reads them: a `[1, 2]` list, a space-separated list, or one value each,
/// where a value that is no number is looked up as a variable name first.
fn numbers(call: &mut Call<'_, '_>) -> Vec<f64> {
    let parts: Vec<String> = call.unnamed.iter().map(Value::text).collect();
    let spread = match parts.as_slice() {
        [one] if one.trim_start().starts_with('[') => json_list(one),
        [one] => one.split(' ').map(str::to_owned).collect(),
        many => many.to_vec(),
    };
    spread
        .into_iter()
        .map(|part| part.trim().to_owned())
        .filter(|part| !part.is_empty())
        .filter_map(|part| match value::number(&part) {
            Some(number) => Some(number),
            None => value::number(&resolved(call, &part)),
        })
        .collect()
}

/// The items of a JSON list, each as the text it stands for.
fn json_list(text: &str) -> Vec<String> {
    match serde_json::from_str::<Json>(text) {
        Ok(Json::Array(items)) => items.iter().map(value::from_json).collect(),
        _ => text.split(' ').map(str::to_owned).collect(),
    }
}

/// SillyTavern's `resolveVariable`: the scope's value, else the chat's, else
/// the shared one, else the name itself.
pub(super) fn resolved(call: &mut Call<'_, '_>, name: &str) -> String {
    let scope = call.scope;
    if call.run.scopes().exists(scope, name) {
        return call
            .run
            .scopes()
            .get(scope, name, None)
            .map(|value| value.text())
            .unwrap_or_default();
    }
    let variables = call.run.variables();
    if let Some(held) = variables.chat().get(name) {
        return value::from_json(held);
    }
    if let Some(held) = variables.global().get(name) {
        return value::from_json(held);
    }
    name.to_owned()
}

/// `/sub`, which takes the first value away from itself and then the rest.
fn difference(values: &[f64]) -> f64 {
    let first = values.first().copied().unwrap_or_default();
    values
        .iter()
        .skip(1)
        .fold(first, |left, right| left - right)
}

fn divide(values: &[f64]) -> f64 {
    ratio(values, |left, right| left / right)
}

fn modulo(values: &[f64]) -> f64 {
    ratio(values, |left, right| left % right)
}

fn power(values: &[f64]) -> f64 {
    let left = values.first().copied().unwrap_or_default();
    let right = values.get(1).copied().unwrap_or_default();
    left.powf(right)
}

/// `/div` and `/mod`, where SillyTavern answers 0 rather than infinity when
/// the second value is zero.
fn ratio(values: &[f64], operation: fn(f64, f64) -> f64) -> f64 {
    let left = values.first().copied().unwrap_or_default();
    let right = values.get(1).copied().unwrap_or_default();
    if right == 0.0 {
        return 0.0;
    }
    operation(left, right)
}

/// JavaScript's `Math.round`, which rounds a half up rather than away from
/// zero, so that -0.5 is -0 and not -1.
fn javascript_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

/// The result as `performOperation` writes it, with `NaN` answering 0.
fn written(value: f64) -> String {
    if value.is_nan() {
        return "0".to_owned();
    }
    value::written(value)
}

/// A fresh fraction in `[0, 1)`, which is what `Math.random` answers.
fn fraction() -> f64 {
    let mut bytes = [0u8; 8];
    getrandom::getrandom(&mut bytes).expect("the system has a random source");
    let drawn = (u64::from_le_bytes(bytes) >> 11) as f64;
    drawn / 9_007_199_254_740_992.0
}
