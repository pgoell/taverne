use serde_json::Value as Json;

use super::value::{self, Value};

/// One scope of a run, by its place in [`Scopes`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ScopeId(usize);

/// The scope chain of one run: a tree of frames, each with its parent.
///
/// SillyTavern gives every closure a `SlashCommandScope` whose parent is the
/// scope it was called from, and a read or a write walks up that chain
/// (`SlashCommandScope.js`). The frames of one run form a stack, because a
/// closure's frame lives exactly as long as the call, so they sit in one
/// vector and a call drops its own frames when it returns.
#[derive(Debug, Default)]
pub struct Scopes {
    frames: Vec<Frame>,
}

#[derive(Debug, Default)]
struct Frame {
    parent: Option<ScopeId>,
    variables: Vec<(String, Value)>,
    macros: Vec<(String, Value)>,
    pipe: Option<Value>,
}

/// A `/let` for a name the scope already holds.
#[derive(Debug)]
pub struct Exists;

/// A write or a read for a name no scope in the chain holds.
#[derive(Debug)]
pub struct NotFound;

impl Scopes {
    /// A new frame under `parent`, or a root frame without one.
    pub fn push(&mut self, parent: Option<ScopeId>) -> ScopeId {
        self.frames.push(Frame {
            parent,
            ..Frame::default()
        });
        ScopeId(self.frames.len() - 1)
    }

    /// How many frames are open, which a caller keeps to drop its own again.
    #[must_use]
    pub fn depth(&self) -> usize {
        self.frames.len()
    }

    /// Drops every frame opened since `depth`.
    pub fn unwind(&mut self, depth: usize) {
        self.frames.truncate(depth);
    }

    /// `/let`: declares `name` in `scope` itself. Shadowing a parent's name is
    /// allowed; a second `/let` for the same name in the same scope is not.
    pub fn declare(&mut self, scope: ScopeId, name: &str, value: Value) -> Result<(), Exists> {
        if self.held(scope, name).is_some() {
            return Err(Exists);
        }
        self.frame_mut(scope)
            .variables
            .push((name.to_owned(), value));
        Ok(())
    }

    /// Whether any scope in the chain holds `name`.
    #[must_use]
    pub fn exists(&self, scope: ScopeId, name: &str) -> bool {
        self.find(scope, name).is_some()
    }

    /// `/var name value`: writes into the nearest scope that holds the name.
    /// With `index` the value goes into the list or the dictionary the name
    /// holds, converted to the JSON type `as_type` names.
    pub fn set(
        &mut self,
        scope: ScopeId,
        name: &str,
        value: Value,
        index: Option<&str>,
        as_type: Option<&str>,
    ) -> Result<(), NotFound> {
        let found = self.find(scope, name).ok_or(NotFound)?;
        let Some(index) = index else {
            *self.held_mut(found, name).ok_or(NotFound)? = value;
            return Ok(());
        };
        let held = self.held(found, name).ok_or(NotFound)?.text();
        let filled = put(&held, index, &value.text(), as_type);
        *self.held_mut(found, name).ok_or(NotFound)? = Value::Text(filled);
        Ok(())
    }

    /// `{{var::name}}` and `/var name`: the value the nearest scope holding the
    /// name carries, read the way SillyTavern reads it, so a value that is a
    /// number comes back as JavaScript writes that number.
    pub fn get(&self, scope: ScopeId, name: &str, index: Option<&str>) -> Result<Value, NotFound> {
        let found = self.find(scope, name).ok_or(NotFound)?;
        let held = self.held(found, name).ok_or(NotFound)?;
        let Some(index) = index else {
            return Ok(match held {
                Value::Closure(closure) => Value::Closure(closure.clone()),
                Value::Text(text) => Value::Text(value::as_read(text)),
            });
        };
        let text = held.text();
        let Ok(holder) = serde_json::from_str::<Json>(&text) else {
            return Ok(Value::Text(value::as_read(&text)));
        };
        Ok(Value::Text(match at(&holder, index) {
            None => String::new(),
            Some(found) => value::as_read(&value::from_json(found)),
        }))
    }

    /// The pipe: the value the scope carries, else the one its parent carries,
    /// and the empty string when no scope in the chain has set one.
    #[must_use]
    pub fn pipe(&self, scope: ScopeId) -> Value {
        let mut at = Some(scope);
        while let Some(id) = at {
            let frame = &self.frames[id.0];
            if let Some(pipe) = &frame.pipe {
                return pipe.clone();
            }
            at = frame.parent;
        }
        Value::default()
    }

    pub fn set_pipe(&mut self, scope: ScopeId, value: Value) {
        self.frame_mut(scope).pipe = Some(value);
    }

    /// `/qr-arg`: a macro the scope chain answers, such as `arg::name` or
    /// `timesIndex`. `overwrite` off leaves a macro of the same name that any
    /// scope in the chain already carries, which is how a Quick Reply's own
    /// arguments beat the fallbacks the script sets.
    pub fn set_macro(&mut self, scope: ScopeId, key: &str, value: Value, overwrite: bool) {
        if !overwrite && self.macros(scope).iter().any(|(held, _)| held == key) {
            return;
        }
        let macros = &mut self.frame_mut(scope).macros;
        match macros.iter_mut().find(|(held, _)| held == key) {
            Some(held) => held.1 = value,
            None => macros.push((key.to_owned(), value)),
        }
    }

    /// Every macro the chain answers, the innermost scope's first, as
    /// SillyTavern's `macroList` orders them.
    #[must_use]
    pub fn macros(&self, scope: ScopeId) -> Vec<(String, Value)> {
        let mut found = Vec::new();
        let mut at = Some(scope);
        while let Some(id) = at {
            let frame = &self.frames[id.0];
            found.extend(frame.macros.iter().cloned());
            at = frame.parent;
        }
        found
    }

    /// Every variable name the chain holds, nearest first, for the frontend's
    /// completion of `{{var::}}`.
    #[must_use]
    pub fn names(&self, scope: ScopeId) -> Vec<String> {
        let mut found: Vec<String> = Vec::new();
        let mut at = Some(scope);
        while let Some(id) = at {
            let frame = &self.frames[id.0];
            for (name, _) in &frame.variables {
                if !found.contains(name) {
                    found.push(name.clone());
                }
            }
            at = frame.parent;
        }
        found
    }

    /// The nearest scope at or above `scope` that holds `name`.
    fn find(&self, scope: ScopeId, name: &str) -> Option<ScopeId> {
        let mut at = Some(scope);
        while let Some(id) = at {
            if self.held(id, name).is_some() {
                return Some(id);
            }
            at = self.frames[id.0].parent;
        }
        None
    }

    fn held(&self, scope: ScopeId, name: &str) -> Option<&Value> {
        self.frames[scope.0]
            .variables
            .iter()
            .find(|(held, _)| held == name)
            .map(|(_, value)| value)
    }

    fn held_mut(&mut self, scope: ScopeId, name: &str) -> Option<&mut Value> {
        self.frames[scope.0]
            .variables
            .iter_mut()
            .find(|(held, _)| held == name)
            .map(|(_, value)| value)
    }

    fn frame_mut(&mut self, scope: ScopeId) -> &mut Frame {
        &mut self.frames[scope.0]
    }
}

/// The value at `index`: the place a number names in a list, or the field any
/// other key names in a dictionary.
fn at<'a>(holder: &'a Json, index: &str) -> Option<&'a Json> {
    match holder {
        Json::Array(items) => items.get(place(index)?),
        Json::Object(fields) => fields.get(index),
        _ => None,
    }
}

/// The stored text with `value` at `index` of the list or the dictionary it
/// holds, as SillyTavern's `setVariable` writes it: a name holding nothing
/// starts a list when the index is a number and a dictionary otherwise, and a
/// name holding something that is no JSON holder keeps what it had.
fn put(held: &str, index: &str, value: &str, as_type: Option<&str>) -> String {
    let typed = convert(value, as_type);
    let holder = serde_json::from_str::<Json>(held).unwrap_or(Json::Null);
    let filled = match (holder, place(index)) {
        (Json::Array(mut items), Some(place)) => {
            if place >= MAX_PLACES {
                return held.to_owned();
            }
            while items.len() <= place {
                items.push(Json::Null);
            }
            items[place] = typed;
            Json::Array(items)
        }
        (Json::Object(mut fields), _) => {
            fields.insert(index.to_owned(), typed);
            Json::Object(fields)
        }
        (Json::Null, Some(place)) if place < MAX_PLACES => {
            let mut items = vec![Json::Null; place];
            items.push(typed);
            Json::Array(items)
        }
        (Json::Null, None) => {
            let mut fields = serde_json::Map::new();
            fields.insert(index.to_owned(), typed);
            Json::Object(fields)
        }
        _ => return held.to_owned(),
    };
    filled.to_string()
}

/// How long a list a write by index will grow, so that one script cannot ask
/// the server for gigabytes. SillyTavern has no limit.
const MAX_PLACES: usize = 1 << 16;

/// The place in a list that `index` names, which is a whole number from zero up.
fn place(index: &str) -> Option<usize> {
    let found = value::number(index)?;
    if found.trunc() != found || found < 0.0 {
        return None;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the value is whole and the conversion is checked against the list's limit"
    )]
    let whole = found as u64;
    usize::try_from(whole).ok()
}

/// A number as JSON holds it, whole where JavaScript holds it whole, so that
/// `2` is written `2` rather than `2.0`.
fn numeric(value: f64) -> Json {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the branch holds only values that fit a i64 exactly"
    )]
    if value.trunc() == value && value.abs() <= 9_007_199_254_740_992.0 {
        return Json::from(value as i64);
    }
    serde_json::Number::from_f64(value).map_or(Json::Null, Json::Number)
}

/// SillyTavern's `convertValueType` in `public/scripts/utils.js`, which the
/// `as=` argument of `/var` picks the JSON type with.
pub(crate) fn convert(value: &str, as_type: Option<&str>) -> Json {
    let Some(as_type) = as_type else {
        return Json::String(value.to_owned());
    };
    match as_type.trim().to_lowercase().as_str() {
        "null" | "undefined" | "none" => Json::Null,
        "number" | "int" | "float" => value::number(value).map_or(Json::Null, numeric),
        "boolean" | "bool" => {
            Json::Bool(["on", "true", "1"].contains(&value.trim().to_lowercase().as_str()))
        }
        "list" | "array" | "dict" | "dictionary" | "object" => {
            serde_json::from_str(value).unwrap_or_else(|_| Json::String(value.to_owned()))
        }
        _ => Json::String(value.to_owned()),
    }
}
