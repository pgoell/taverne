use serde_json::{Map, Number, Value};

use crate::prompt::macros::registry::{ArgType, Args, Def, Lookup};

/// Which of the two stores a variable reads and writes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Store {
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

/// How long a list `{{setvarkey}}` will grow to reach a place in it.
/// JavaScript fills the places in between with nothing and SillyTavern lets it;
/// stopping here keeps one macro from asking the server for gigabytes.
const MAX_PLACES: usize = 1 << 16;

/// The longest value, in bytes as it is written to the chat file, that a macro
/// may store. SillyTavern has no limit, but `{{addvar::a::{{getvar::a}}}}`
/// doubles a value on each call, so a card repeating it could otherwise grow
/// one value past the server's memory. A write that would pass this is
/// dropped and the name keeps what it held.
pub const MAX_VALUE_BYTES: usize = 1 << 20;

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

    /// `now`, as the file holds it this moment, with what this store changed
    /// against `before` applied: the names it set, and the names it removed.
    ///
    /// A run reads the two stores when it starts and writes them when it
    /// ends, so a name someone else wrote in between would be lost by writing
    /// the whole map back. This keeps that name and writes only what the run
    /// itself touched.
    #[must_use]
    pub fn applied(
        &self,
        scope: Store,
        before: &Map<String, Value>,
        mut now: Map<String, Value>,
    ) -> Map<String, Value> {
        let after = self.store(scope);
        for (name, value) in after {
            if before.get(name) != Some(value) {
                now.insert(name.clone(), value.clone());
            }
        }
        for name in before.keys() {
            if !after.contains_key(name) {
                now.remove(name);
            }
        }
        now
    }

    /// The value as text, a value JSON holds as text and nothing else written
    /// the way JSON writes it, so that an object or a list arrives as the text
    /// SillyTavern's `JSON.stringify` makes of it. A name the store does not
    /// carry, or carries as `null`, is empty.
    fn stored(&self, scope: Store, name: &str) -> String {
        match self.store(scope).get(name) {
            None | Some(Value::Null) => String::new(),
            Some(Value::String(text)) => text.clone(),
            Some(value) => value.to_string(),
        }
    }

    /// What `{{getvar}}` and `/getvar` answer: the stored value, read the way
    /// JavaScript reads it.
    #[must_use]
    pub fn read(&self, scope: Store, name: &str) -> String {
        as_read(&self.stored(scope, name))
    }

    /// What `{{getvarkey}}` and `/getvar index=` answer: the value at `key` of
    /// the list or the object the name holds. A name holding neither reads as
    /// itself, which is what SillyTavern answers once parsing its value has
    /// failed.
    #[must_use]
    pub fn read_at(&self, scope: Store, name: &str, key: &str) -> String {
        let text = self.stored(scope, name);
        let Ok(holder) = serde_json::from_str::<Value>(&text) else {
            return as_read(&text);
        };
        match at(&holder, key) {
            None => String::new(),
            Some(found) => as_read(&written(found)),
        }
    }

    /// Stores `value` under `name`. A value past [`MAX_VALUE_BYTES`] is
    /// dropped and the name keeps what it held.
    pub fn write(&mut self, scope: Store, name: &str, value: Value) {
        let size = match &value {
            Value::String(text) => text.len(),
            value => value.to_string().len(),
        };
        if size > MAX_VALUE_BYTES {
            return;
        }
        self.store_mut(scope).insert(name.to_owned(), value);
    }

    /// Puts `value` at `key` of the list or the object the name holds, making
    /// one when the name holds nothing: a list when the key is a number, an
    /// object otherwise. A name holding something else keeps it, as it does in
    /// SillyTavern, where parsing its value fails.
    /// `value` is the JSON the `as=` argument of `/setvar` asked for, and the
    /// text itself where nothing asked.
    pub fn write_at(&mut self, scope: Store, name: &str, key: &str, value: Value) {
        let holder = if self.store(scope).contains_key(name) {
            serde_json::from_str::<Value>(&self.stored(scope, name)).ok()
        } else {
            Some(Value::Null)
        };
        let filled = holder.and_then(|holder| put(holder, key, value));
        if let Some(filled) = filled {
            self.write(scope, name, Value::String(filled.to_string()));
        }
    }

    /// What `{{addvar}}` and `/addvar` leave in the store, and the text
    /// `/addvar` answers: one more item where the name holds a list, the sum
    /// where both sides read as numbers, and the two of them joined otherwise.
    /// The item a list takes is `value` as it stands, so `/incvar` on a list
    /// appends the number 1 and `/addvar list 1` appends the text.
    pub fn add(&mut self, scope: Store, name: &str, value: &Value) -> String {
        let current = self.read(scope, name);
        let given = written(value);
        if let Some(mut items) = list(&current) {
            items.push(value.clone());
            let held = Value::Array(items);
            let answer = as_string(&held);
            self.write(scope, name, Value::String(held.to_string()));
            return answer;
        }
        let summed = number(&current)
            .zip(number(&given))
            .and_then(|(left, right)| numeric(left + right));
        let stored = summed.unwrap_or_else(|| Value::String(format!("{current}{given}")));
        let answer = as_string(&stored);
        self.write(scope, name, stored);
        answer
    }

    /// Whether the store carries `name` at all, which is `{{hasvar}}`.
    #[must_use]
    pub fn has(&self, scope: Store, name: &str) -> bool {
        self.store(scope).contains_key(name)
    }

    /// Takes `name` out of the store, leaving a name it does not carry alone.
    pub fn delete(&mut self, scope: Store, name: &str) {
        self.store_mut(scope).shift_remove(name);
    }

    /// One whole store, which `/listvar` reads.
    #[must_use]
    pub fn store(&self, scope: Store) -> &Map<String, Value> {
        match scope {
            Store::Chat => &self.chat,
            Store::Global => &self.global,
        }
    }

    fn store_mut(&mut self, scope: Store) -> &mut Map<String, Value> {
        match scope {
            Store::Chat => &mut self.chat,
            Store::Global => &mut self.global,
        }
    }
}

/// SillyTavern 1.19.0's variable macros, which read and write the stores
/// `public/scripts/variables.js` keeps. Each one has a `global` form that does
/// the same to the store every chat shares.
///
/// They stand in tables of their own because they are the only macros that
/// write, and because the registry's own tables keep each family beside what it
/// reaches. The legacy engine ran one of these tables per pass, in the order
/// they stand here, so every write happened before any read.
///
/// `{{deletevar}}`, `{{setvarkey}}` and `{{getvarkey}}` are newer than that
/// engine; they go with the pass that does what they do.
pub(in crate::prompt::macros) const SETS: &[Def] = &[
    Def {
        names: &["setvar"],
        min_args: 2,
        args: NAME_AND_VALUE,
        look_up: |call| set(call, Store::Chat),
        ..Def::PLAIN
    },
    Def {
        names: &["setglobalvar"],
        min_args: 2,
        args: NAME_AND_VALUE,
        look_up: |call| set(call, Store::Global),
        ..Def::PLAIN
    },
    Def {
        names: &["setvarkey", "setvarindex"],
        min_args: 3,
        args: NAME_KEY_AND_VALUE,
        look_up: |call| set_at(call, Store::Chat),
        ..Def::PLAIN
    },
    Def {
        names: &["setglobalvarkey", "setglobalvarindex"],
        min_args: 3,
        args: NAME_KEY_AND_VALUE,
        look_up: |call| set_at(call, Store::Global),
        ..Def::PLAIN
    },
    Def {
        names: &["deletevar", "flushvar"],
        min_args: 1,
        args: NAME,
        look_up: |call| delete(call, Store::Chat),
        ..Def::PLAIN
    },
    Def {
        names: &["deleteglobalvar", "flushglobalvar"],
        min_args: 1,
        args: NAME,
        look_up: |call| delete(call, Store::Global),
        ..Def::PLAIN
    },
];

/// `{{addvar}}`, the legacy engine's second variable pass.
pub(in crate::prompt::macros) const ADDS: &[Def] = &[
    Def {
        names: &["addvar"],
        min_args: 2,
        args: NAME_AND_VALUE,
        look_up: |call| add(call, Store::Chat),
        ..Def::PLAIN
    },
    Def {
        names: &["addglobalvar"],
        min_args: 2,
        args: NAME_AND_VALUE,
        look_up: |call| add(call, Store::Global),
        ..Def::PLAIN
    },
];

/// `{{incvar}}`, the legacy engine's third variable pass.
pub(in crate::prompt::macros) const INCREMENTS: &[Def] = &[
    Def {
        names: &["incvar"],
        min_args: 1,
        args: NAME,
        look_up: |call| step(call, Store::Chat, 1.0),
        ..Def::PLAIN
    },
    Def {
        names: &["incglobalvar"],
        min_args: 1,
        args: NAME,
        look_up: |call| step(call, Store::Global, 1.0),
        ..Def::PLAIN
    },
];

/// `{{decvar}}`, the legacy engine's fourth variable pass.
pub(in crate::prompt::macros) const DECREMENTS: &[Def] = &[
    Def {
        names: &["decvar"],
        min_args: 1,
        args: NAME,
        look_up: |call| step(call, Store::Chat, -1.0),
        ..Def::PLAIN
    },
    Def {
        names: &["decglobalvar"],
        min_args: 1,
        args: NAME,
        look_up: |call| step(call, Store::Global, -1.0),
        ..Def::PLAIN
    },
];

/// The macros that only read, which the legacy engine ran last of the family.
pub(in crate::prompt::macros) const READS: &[Def] = &[
    Def {
        names: &["getvar"],
        min_args: 1,
        args: NAME,
        look_up: |call| get(call, Store::Chat),
        ..Def::PLAIN
    },
    Def {
        names: &["getglobalvar"],
        min_args: 1,
        args: NAME,
        look_up: |call| get(call, Store::Global),
        ..Def::PLAIN
    },
    Def {
        names: &["getvarkey", "getvarindex"],
        min_args: 2,
        args: NAME_AND_KEY,
        look_up: |call| get_at(call, Store::Chat),
        ..Def::PLAIN
    },
    Def {
        names: &["getglobalvarkey", "getglobalvarindex"],
        min_args: 2,
        args: NAME_AND_KEY,
        look_up: |call| get_at(call, Store::Global),
        ..Def::PLAIN
    },
    Def {
        names: &["hasvar", "varexists"],
        min_args: 1,
        args: NAME,
        look_up: |call| has(call, Store::Chat),
        ..Def::PLAIN
    },
    Def {
        names: &["hasglobalvar", "globalvarexists"],
        min_args: 1,
        args: NAME,
        look_up: |call| has(call, Store::Global),
        ..Def::PLAIN
    },
];

const NAME: Args = Args::Fixed(&[ArgType::Text]);
const NAME_AND_VALUE: Args = Args::Fixed(&[ArgType::Text, ArgType::Text]);
const NAME_AND_KEY: Args = Args::Fixed(&[ArgType::Text, ArgType::Text]);
const NAME_KEY_AND_VALUE: Args = Args::Fixed(&[ArgType::Text, ArgType::Text, ArgType::Text]);

/// `{{setvar::name::value}}`, which stores the value as text and writes
/// nothing where it stands.
fn set(call: &mut Lookup, scope: Store) -> Option<String> {
    let (name, value) = (call.arg(0), call.arg(1));
    call.engine
        .variables()
        .write(scope, name, Value::String(value.to_owned()));
    Some(String::new())
}

/// `{{setvarkey::name::key::value}}`, which writes nothing where it stands.
fn set_at(call: &mut Lookup, scope: Store) -> Option<String> {
    let (name, key, value) = (call.arg(0), call.arg(1), call.arg(2));
    let value = Value::String(value.to_owned());
    call.engine.variables().write_at(scope, name, key, value);
    Some(String::new())
}

/// `{{getvar::name}}`.
fn get(call: &mut Lookup, scope: Store) -> Option<String> {
    let name = call.arg(0);
    Some(call.engine.variables().read(scope, name))
}

/// `{{getvarkey::name::key}}`.
fn get_at(call: &mut Lookup, scope: Store) -> Option<String> {
    let (name, key) = (call.arg(0), call.arg(1));
    Some(call.engine.variables().read_at(scope, name, key))
}

/// `{{hasvar::name}}`, which answers `true` or `false`.
fn has(call: &mut Lookup, scope: Store) -> Option<String> {
    let name = call.arg(0);
    Some(call.engine.variables().has(scope, name).to_string())
}

/// `{{deletevar::name}}`, which writes nothing where it stands and leaves a
/// name nobody set alone.
fn delete(call: &mut Lookup, scope: Store) -> Option<String> {
    let name = call.arg(0);
    call.engine.variables().delete(scope, name);
    Some(String::new())
}

/// `{{addvar::name::value}}`, which writes nothing where it stands.
fn add(call: &mut Lookup, scope: Store) -> Option<String> {
    let (name, value) = (call.arg(0), call.arg(1));
    let value = Value::String(value.to_owned());
    call.engine.variables().add(scope, name, &value);
    Some(String::new())
}

/// `{{incvar::name}}` and `{{decvar::name}}`, which store the new value and
/// write it where they stand. A value that is no number counts as zero, so
/// that the store never has to hold the `NaN` JSON cannot write.
fn step(call: &mut Lookup, scope: Store, by: f64) -> Option<String> {
    let name = call.arg(0);
    let variables = call.engine.variables();
    let current = number(&variables.read(scope, name)).unwrap_or_default();
    variables.write(scope, name, numeric(current + by)?);
    Some(variables.read(scope, name))
}

/// A value as JavaScript's `String(value)` writes it, which is what
/// `/addvar` and its kin answer: a list as its items joined by commas, where
/// `JSON.stringify` would have written the brackets.
fn as_string(value: &Value) -> String {
    match value {
        Value::Array(items) => items
            .iter()
            .map(|item| match item {
                Value::Null => String::new(),
                item => as_string(item),
            })
            .collect::<Vec<_>>()
            .join(","),
        value => written(value),
    }
}

/// The list the stored text holds, when it holds one.
fn list(current: &str) -> Option<Vec<Value>> {
    match serde_json::from_str(current) {
        Ok(Value::Array(items)) => Some(items),
        _ => None,
    }
}

/// The value at `key`: the place a number names in a list, or the field any
/// other key names in an object.
fn at<'a>(holder: &'a Value, key: &str) -> Option<&'a Value> {
    match holder {
        Value::Array(items) => items.get(place(key)?),
        Value::Object(fields) => fields.get(key),
        _ => None,
    }
}

/// `holder` with `value` at `key`, or `None` when nothing is to be stored.
fn put(holder: Value, key: &str, value: Value) -> Option<Value> {
    match holder {
        Value::Null if number(key).is_none() => Some(Value::Object(field(key, value))),
        Value::Null => filled(Vec::new(), place(key), value),
        Value::Array(items) if number(key).is_some() => filled(items, place(key), value),
        Value::Array(items) => Some(Value::Array(items)),
        Value::Object(mut fields) => {
            fields.insert(key.to_owned(), value);
            Some(Value::Object(fields))
        }
        _ => None,
    }
}

fn field(key: &str, value: Value) -> Map<String, Value> {
    let mut fields = Map::new();
    fields.insert(key.to_owned(), value);
    fields
}

/// `items` with `value` at `place`, and nothing in the places before it that
/// the list did not reach yet. A place no list has, such as a negative one,
/// leaves the list as it is, which is what JavaScript's `JSON.stringify` makes
/// of the field it put the value in instead.
fn filled(mut items: Vec<Value>, place: Option<usize>, value: Value) -> Option<Value> {
    let Some(place) = place else {
        return Some(Value::Array(items));
    };
    if place >= MAX_PLACES {
        return None;
    }
    while items.len() <= place {
        items.push(Value::Null);
    }
    items[place] = value;
    Some(Value::Array(items))
}

/// The place in a list that `key` names, which is a whole number from zero up.
fn place(key: &str) -> Option<usize> {
    let found = number(key)?;
    if found.trunc() != found {
        return None;
    }
    usize::try_from(found as i64).ok()
}

/// A value as JavaScript writes it where a string is wanted: the string itself,
/// and anything else the way `JSON.stringify` writes it.
fn written(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        value => value.to_string(),
    }
}

/// A stored value as the `{{getvar}}` family answers it: a value that reads as
/// a number comes back as JavaScript writes that number, so that `1.50` arrives
/// as `1.5`, and everything else comes back as it was stored.
fn as_read(text: &str) -> String {
    if text.trim().is_empty() {
        return text.to_owned();
    }
    number(text)
        .and_then(numeric)
        .map_or_else(|| text.to_owned(), |value| value.to_string())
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
