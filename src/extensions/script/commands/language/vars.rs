use std::sync::Arc;

use crate::extensions::script::commands::{AS_TYPE, Act, Arg, Call, Command, Kind};
use crate::extensions::script::parse::{self, Shape};
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::Value;

/// The scope variables, and the two commands that turn a closure into text and
/// back.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["let"],
        shape: Shape::split_count(1),
        named: &[Arg::text("key").of(Kind::VarName)],
        act: Act::Now(declare),
    },
    Command {
        names: &["var"],
        shape: Shape::split_count(1),
        named: &[
            Arg::text("key").of(Kind::VarName),
            Arg::text("index"),
            AS_TYPE,
        ],
        act: Act::Now(variable),
    },
    Command {
        names: &["qr-arg"],
        shape: Shape::split_count(2),
        named: &[],
        act: Act::Now(argument),
    },
    Command {
        names: &["closure-serialize"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(serialize),
    },
    Command {
        names: &["closure-deserialize"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(deserialize),
    },
];

/// `/let x 1` and `/let key=x 1`: declares a variable in the current scope.
/// Shadowing a parent's name is allowed; declaring one twice in the same scope
/// is not.
fn declare(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let (name, value) = named(call)?;
    let scope = call.scope;
    let held = value.clone().unwrap_or_default();
    call.run
        .scopes()
        .declare(scope, &name, held)
        .map_err(|_| Error::refused(format!("variable named \"{name}\" already exists")))?;
    Ok(value.unwrap_or_default())
}

/// `/var x` reads, `/var x 1` and `/var key=x 1` write, in the nearest scope
/// that holds the name. `index=` reaches into the list or the dictionary the
/// name holds and `as=` says what JSON type the value takes there.
fn variable(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let (name, value) = named(call)?;
    let scope = call.scope;
    let index = call.named.text("index");
    let Some(value) = value else {
        return call
            .run
            .scopes()
            .get(scope, &name, index.as_deref())
            .map_err(|_| Error::refused(format!("no such variable: \"{name}\"")));
    };
    let as_type = call.named.text("as");
    call.run
        .scopes()
        .set(
            scope,
            &name,
            value.clone(),
            index.as_deref(),
            as_type.as_deref(),
        )
        .map_err(|_| Error::refused(format!("no such variable: \"{name}\"")))?;
    Ok(value)
}

/// `/qr-arg name value`: a fallback for the `{{arg::name}}` macro of the
/// running Quick Reply. A name holding a `*` only fills in where the Quick
/// Reply was given nothing.
fn argument(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let name = call.first().text();
    if name.is_empty() {
        return Err(Error::refused("/qr-arg needs an argument name"));
    }
    let value = call.unnamed.get(1).cloned().unwrap_or_default();
    let overwrite = name.contains('*');
    let scope = call.scope;
    call.run
        .scopes()
        .set_macro(scope, &format!("arg::{name}"), value, overwrite);
    Ok(Value::default())
}

/// `/closure-serialize {: … :}`: the closure's own source, so a variable can
/// hold it as text.
fn serialize(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let given = call.first();
    let Some(closure) = given.as_closure() else {
        return Err(Error::refused("unnamed argument must be a closure"));
    };
    Ok(Value::Text(closure.raw_text.clone()))
}

/// `/closure-deserialize text`: the closure that text spells out.
fn deserialize(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let text = call.text();
    let closure = parse::parse(&text, call.flags, call.run.registry())?;
    Ok(Value::Closure(Arc::new(closure)))
}

/// The name and the value of `/let` and `/var`: `key=` names the variable and
/// forces a write, and without it the first part of the unnamed argument is
/// the name and the rest the value.
fn named(call: &mut Call<'_, '_>) -> Result<(String, Option<Value>), Error> {
    if let Some(key) = call.named.get("key") {
        let name = key
            .as_text()
            .ok_or_else(|| Error::refused("key must be a string"))?
            .to_owned();
        return Ok((name, (call.has_unnamed).then(|| rest(&call.unnamed, 0))));
    }
    let first = call
        .unnamed
        .first()
        .ok_or_else(|| Error::refused("key must be a string"))?;
    let name = first
        .as_text()
        .ok_or_else(|| Error::refused("key must be a string"))?
        .to_owned();
    Ok((
        name,
        (call.unnamed.len() > 1).then(|| rest(&call.unnamed, 1)),
    ))
}

/// The value the parts from `at` on stand for: a closure as it is, and
/// several text parts joined by a space, as SillyTavern joins them.
fn rest(parts: &[Value], at: usize) -> Value {
    let left = &parts[at.min(parts.len())..];
    match left.first() {
        None => Value::default(),
        Some(Value::Closure(closure)) => Value::Closure(closure.clone()),
        Some(Value::Text(_)) => {
            Value::Text(left.iter().map(Value::text).collect::<Vec<_>>().join(" "))
        }
    }
}
