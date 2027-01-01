use crate::extensions::script::commands::{Arg, Call, is_off, is_on};
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::{self, Value};

/// The names `/if` and `/while` take their left operand under.
const LEFT: [&str; 4] = ["a", "left", "first", "x"];

/// The names they take their right operand under.
const RIGHT: [&str; 4] = ["b", "right", "second", "y"];

pub(super) const fn comparison(extra: Arg) -> [Arg; 10] {
    let [a, left, first, x] = LEFT;
    let [b, right, second, y] = RIGHT;
    [
        Arg::text(left),
        Arg::text(right),
        Arg::text("rule").among(&["eq", "neq", "gt", "gte", "lt", "lte", "in", "nin", "not"]),
        extra,
        Arg::text(a),
        Arg::text(b),
        Arg::text(first),
        Arg::text(second),
        Arg::text(x),
        Arg::text(y),
    ]
}

/// One operand of a comparison, as SillyTavern's `getOperand` reads it: a
/// number where the text is one, and text otherwise.
#[derive(Clone, Debug, PartialEq)]
pub enum Operand {
    Number(f64),
    Text(String),
}

impl Operand {
    fn of(text: &str) -> Self {
        if text.is_empty() {
            return Self::Text(String::new());
        }
        match value::number(text).filter(|_| !text.trim().is_empty()) {
            Some(number) => Self::Number(number),
            None => Self::Text(text.to_owned()),
        }
    }

    /// The operand as a string, which is what a comparison of a number
    /// against text falls back to.
    fn text(&self) -> String {
        match self {
            Self::Number(number) => value::written(*number),
            Self::Text(text) => text.clone(),
        }
    }

    /// Whether JavaScript reads the operand as true: a number that is not
    /// zero, or a string that is not empty.
    fn truthy(&self) -> bool {
        match self {
            Self::Number(number) => *number != 0.0 && !number.is_nan(),
            Self::Text(text) => !text.is_empty(),
        }
    }
}

/// The two operands of `/if` or `/while` and the rule between them.
///
/// Each operand is read in SillyTavern's order: a number, else a scope
/// variable, else a chat variable, else a shared variable, else the text
/// itself (`variables.js#parseBooleanOperands`). So `/if left=score` compares
/// the value of `score` and `/if left=6` the number six.
pub fn operands(call: &mut Call<'_, '_>) -> (Option<Operand>, Option<Operand>, Option<String>) {
    let left = call.named.any(&LEFT).cloned();
    let right = call.named.any(&RIGHT).cloned();
    let rule = call.named.text("rule");
    (
        left.map(|value| operand(call, &value)),
        right.map(|value| operand(call, &value)),
        rule,
    )
}

fn operand(call: &mut Call<'_, '_>, given: &Value) -> Operand {
    let text = given.text();
    if text.is_empty() {
        return Operand::Text(String::new());
    }
    if let Some(number) = value::number(&text).filter(|_| !text.trim().is_empty()) {
        return Operand::Number(number);
    }
    let scope = call.scope;
    if call.run.scopes().exists(scope, &text) {
        let held = call
            .run
            .scopes()
            .get(scope, &text, None)
            .map(|value| value.text())
            .unwrap_or_default();
        return Operand::of(&held);
    }
    for store in [Store::Chat, Store::Shared] {
        if let Some(held) = stored(call, store, &text) {
            return Operand::of(&held);
        }
    }
    Operand::Text(text)
}

enum Store {
    Chat,
    Shared,
}

/// The value one of the two variable stores holds for `name`, read the way
/// SillyTavern's `getLocalVariable` reads it.
fn stored(call: &mut Call<'_, '_>, store: Store, name: &str) -> Option<String> {
    let variables = call.run.variables();
    let held = match store {
        Store::Chat => variables.chat(),
        Store::Shared => variables.global(),
    };
    held.get(name).map(value::from_json)
}

/// Whether the rule holds between the two operands, as SillyTavern's
/// `evalBoolean` decides it.
///
/// With no right operand the left one is tested for truth, and `not` turns
/// that around. Numbers are compared as numbers, except by `in` and `nin`,
/// which always compare text; everything else is compared as text, ignoring
/// case.
pub fn holds(
    rule: Option<&str>,
    left: Option<&Operand>,
    right: Option<&Operand>,
) -> Result<bool, Error> {
    let Some(left) = left else {
        return Err(Error::refused("left operand is not provided"));
    };
    let Some(right) = right else {
        return match rule {
            None | Some("not") => Ok(truth(left, rule != Some("not"))),
            Some(rule) => Err(Error::refused(format!(
                "unknown boolean comparison rule for a truthy check, which takes no rule or \"not\": {rule}"
            ))),
        };
    };
    let rule = rule.unwrap_or("eq");
    if let (Operand::Number(left), Operand::Number(right)) = (left, right) {
        match rule {
            "gt" => return Ok(left > right),
            "gte" => return Ok(left >= right),
            "lt" => return Ok(left < right),
            "lte" => return Ok(left <= right),
            "eq" => return Ok(left == right),
            "neq" => return Ok(left != right),
            "in" | "nin" => {}
            other => {
                return Err(Error::refused(format!(
                    "unknown boolean comparison rule for numbers, which take gt, gte, lt, lte, eq or neq: {other}"
                )));
            }
        }
    }
    let (left, right) = (left.text().to_lowercase(), right.text().to_lowercase());
    match rule {
        "in" => Ok(left.contains(&right)),
        "nin" => Ok(!left.contains(&right)),
        "eq" => Ok(left == right),
        "neq" => Ok(left != right),
        other => Err(Error::refused(format!(
            "unknown boolean comparison rule for text, which takes in, nin, eq or neq: {other}"
        ))),
    }
}

/// The truth check: `on`, `true` and `1` are true whatever they stand in,
/// `off`, `false` and `0` are false, and anything else goes by whether
/// JavaScript reads it as true.
fn truth(left: &Operand, when_true: bool) -> bool {
    let text = left.text();
    if is_on(&text) {
        return when_true;
    }
    if is_off(&text) {
        return !when_true;
    }
    if left.truthy() { when_true } else { !when_true }
}
