use serde_json::{Map, Number, Value};

use crate::prompt::macros::registry::{ArgType, Args, Def, Lookup};

/// Which of the two stores a macro reads and writes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Scope {
    /// The chat's own variables, in `chat_metadata.variables` of the chat
    /// file.
    Chat,
    /// The variables every chat shares, in `extension_settings.variables.global`
    /// of `settings.json`.
    Global,
}

/// Up to where a whole number survives the trip through a `f64`, which is
/// JavaScript's `Number.MAX_SAFE_INTEGER` plus one.
const WHOLE: f64 = 9_007_199_254_740_992.0;

/// The variables a preset or a card keeps state in, both stores at once.
///
/// The caller fills it from the chat file and from `settings.json`, hands it to
/// [`evaluate`](crate::prompt::macros::engine::evaluate) for every text of one
/// prompt in turn, and writes the two stores back where they came from. A
/// value is JSON because that is what the two files hold: `{{setvar}}` writes
/// text, `{{addvar}}` can write a number, and an entry SillyTavern's own
/// interface wrote can hold anything at all.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Variables {
    chat: Map<String, Value>,
    global: Map<String, Value>,
}

impl Variables {
    /// A store over the two maps the two files hold, each empty when its file
    /// carries none.
    #[must_use]
    pub fn new(chat: Option<&Map<String, Value>>, global: Option<&Map<String, Value>>) -> Self {
        Self {
            chat: chat.cloned().unwrap_or_default(),
            global: global.cloned().unwrap_or_default(),
        }
    }

    /// The chat's own variables, to save in `chat_metadata.variables`.
    #[must_use]
    pub fn chat(&self) -> &Map<String, Value> {
        &self.chat
    }

    /// The variables every chat shares, to save in `settings.json`.
    #[must_use]
    pub fn global(&self) -> &Map<String, Value> {
        &self.global
    }

    /// What `{{getvar}}` answers: the value as text, a value JSON holds as
    /// text and nothing else written the way JSON writes it, so that an object
    /// or a list arrives as the text SillyTavern's `JSON.stringify` makes of
    /// it. A name the store does not carry, or carries as `null`, is empty.
    fn read(&self, scope: Scope, name: &str) -> String {
        match self.store(scope).get(name) {
            None | Some(Value::Null) => String::new(),
            Some(Value::String(text)) => text.clone(),
            Some(value) => value.to_string(),
        }
    }

    fn write(&mut self, scope: Scope, name: &str, value: Value) {
        self.store_mut(scope).insert(name.to_owned(), value);
    }

    fn store(&self, scope: Scope) -> &Map<String, Value> {
        match scope {
            Scope::Chat => &self.chat,
            Scope::Global => &self.global,
        }
    }

    fn store_mut(&mut self, scope: Scope) -> &mut Map<String, Value> {
        match scope {
            Scope::Chat => &mut self.chat,
            Scope::Global => &mut self.global,
        }
    }
}

/// SillyTavern 1.19.0's variable macros, which read and write the stores
/// `public/scripts/variables.js` keeps. Each one has a `global` form that does
/// the same to the store every chat shares.
///
/// They stand in a table of their own because they are the only macros that
/// write, and because the registry's own table has grown as far as this repo
/// lets a file grow.
pub(in crate::prompt::macros) const DEFS: &[Def] = &[
    Def {
        names: &["getvar"],
        min_args: 1,
        args: NAME,
        look_up: |call| Some(call.variables.read(Scope::Chat, call.arg(0))),
    },
    Def {
        names: &["getglobalvar"],
        min_args: 1,
        args: NAME,
        look_up: |call| Some(call.variables.read(Scope::Global, call.arg(0))),
    },
    Def {
        names: &["setvar"],
        min_args: 2,
        args: NAME_AND_VALUE,
        look_up: |call| set(call, Scope::Chat),
    },
    Def {
        names: &["setglobalvar"],
        min_args: 2,
        args: NAME_AND_VALUE,
        look_up: |call| set(call, Scope::Global),
    },
    Def {
        names: &["addvar"],
        min_args: 2,
        args: NAME_AND_VALUE,
        look_up: |call| add(call, Scope::Chat),
    },
    Def {
        names: &["addglobalvar"],
        min_args: 2,
        args: NAME_AND_VALUE,
        look_up: |call| add(call, Scope::Global),
    },
    Def {
        names: &["incvar"],
        min_args: 1,
        args: NAME,
        look_up: |call| step(call, Scope::Chat, 1.0),
    },
    Def {
        names: &["incglobalvar"],
        min_args: 1,
        args: NAME,
        look_up: |call| step(call, Scope::Global, 1.0),
    },
    Def {
        names: &["decvar"],
        min_args: 1,
        args: NAME,
        look_up: |call| step(call, Scope::Chat, -1.0),
    },
    Def {
        names: &["decglobalvar"],
        min_args: 1,
        args: NAME,
        look_up: |call| step(call, Scope::Global, -1.0),
    },
];

const NAME: Args = Args::Fixed(&[ArgType::Text]);
const NAME_AND_VALUE: Args = Args::Fixed(&[ArgType::Text, ArgType::Text]);

/// `{{setvar::name::value}}`, which stores the value as text and writes
/// nothing where it stands.
fn set(call: &mut Lookup, scope: Scope) -> Option<String> {
    let (name, value) = (call.arg(0), call.arg(1));
    call.variables
        .write(scope, name, Value::String(value.to_owned()));
    Some(String::new())
}

/// `{{addvar::name::value}}`, which writes nothing where it stands.
fn add(call: &mut Lookup, scope: Scope) -> Option<String> {
    let (name, value) = (call.arg(0), call.arg(1));
    let current = call.variables.read(scope, name);
    call.variables.write(scope, name, added(&current, value));
    Some(String::new())
}

/// `{{incvar::name}}` and `{{decvar::name}}`, which store the new value and
/// write it where they stand. A value that is no number counts as zero, so
/// that the store never has to hold the `NaN` JSON cannot write.
fn step(call: &mut Lookup, scope: Scope, by: f64) -> Option<String> {
    let name = call.arg(0);
    let current = number(&call.variables.read(scope, name)).unwrap_or_default();
    call.variables.write(scope, name, numeric(current + by)?);
    Some(call.variables.read(scope, name))
}

/// What `{{addvar}}` leaves in the store: one more item when the value in it
/// is a list, the sum when both sides are numbers, and the two of them joined
/// otherwise. The item a list takes is the text as it was written, so
/// `{{addvar::list::2}}` appends `"2"`.
fn added(current: &str, value: &str) -> Value {
    if let Some(mut items) = list(current) {
        items.push(Value::String(value.to_owned()));
        return Value::String(Value::Array(items).to_string());
    }
    number(current)
        .zip(number(value))
        .and_then(|(left, right)| numeric(left + right))
        .unwrap_or_else(|| Value::String(format!("{current}{value}")))
}

/// The list the stored text holds, when it holds one.
fn list(current: &str) -> Option<Vec<Value>> {
    match serde_json::from_str(current) {
        Ok(Value::Array(items)) => Some(items),
        _ => None,
    }
}

/// JavaScript's `Number(text)`, which the variable macros read their operands
/// with: the space around a number is ignored, nothing at all counts as zero,
/// and `None` stands for the `NaN` anything else answers. A number JSON cannot
/// write, such as the infinity `1e999` reaches, counts as none as well, and so
/// does the `0x10` spelling that JavaScript alone reads.
fn number(text: &str) -> Option<f64> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Some(0.0);
    }
    trimmed
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
}

/// `value` as JSON holds it, a whole number without a fraction so that the
/// store carries `2` where JavaScript carries `2`, and `None` for a number
/// JSON cannot write.
fn numeric(value: f64) -> Option<Value> {
    let whole = value.trunc();
    if whole == value && whole.abs() <= WHOLE {
        return Some(Value::from(whole as i64));
    }
    Number::from_f64(value).map(Value::Number)
}
