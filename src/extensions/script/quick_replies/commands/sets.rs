//! The commands over the set files themselves.

use serde_json::Value as Json;

use super::{missing, store, switch, unnamed_set, written};
use crate::extensions::script::commands::{Act, Arg, Call, Command, is_on};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::Value;
use crate::format::quick_reply::Set;

/// The four commands over the set files.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["qr-set-list"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(list),
    },
    Command {
        names: &["qr-set-create", "qr-presetadd"],
        shape: Shape::WHOLE,
        named: SWITCHES,
        act: Act::Now(create),
    },
    Command {
        names: &["qr-set-update", "qr-presetupdate"],
        shape: Shape::WHOLE,
        named: SWITCHES,
        act: Act::Now(update),
    },
    Command {
        names: &["qr-set-delete", "qr-presetdelete"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(delete),
    },
];

/// The set's own three switches, and the name SillyTavern reads over the
/// unnamed argument.
const SWITCHES: &[Arg] = &[
    Arg::text("name"),
    switch("nosend"),
    switch("before"),
    switch("inject"),
];

/// `/qr-set-list`, `/qr-set-list global` and `/qr-set-list chat`: the names of
/// every set, of the global list, or of the chat's own list, as a JSON list.
fn list(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let state = call.run.state();
    let names = match call.text().trim() {
        "global" => store::global(&store::read_settings(state)?)
            .set_list
            .iter()
            .map(|link| link.set.clone())
            .collect(),
        "chat" => store::of_chat(state, &super::site(call))?
            .set_list
            .iter()
            .map(|link| link.set.clone())
            .collect(),
        _ => store::names(state)?,
    };
    let listed: Vec<Json> = names.into_iter().map(Json::String).collect();
    Ok(Value::Text(Json::Array(listed).to_string()))
}

/// `/qr-set-create MySet`: a set of that name, holding no replies, over a set
/// of that name if there is one.
fn create(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let Some(name) = name_of(call) else {
        return Err(Error::refused("/qr-set-create needs the name of a set"));
    };
    let mut set = Set::new(name);
    flags(call, &mut set);
    written(call, &set)
}

/// `/qr-set-update MySet nosend=true`: the set's own three switches.
///
/// A switch the call leaves out is turned off, which is what `updateSet`
/// does with it
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/quick-reply/api/QuickReplyApi.js#L425>).
fn update(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let Some(name) = name_of(call) else {
        return Err(Error::refused("/qr-set-update needs the name of a set"));
    };
    let Some(mut set) = store::read(call.run.state(), &name)? else {
        return Ok(missing());
    };
    flags(call, &mut set);
    written(call, &set)
}

/// `/qr-set-delete MySet`: deletes the set's file.
fn delete(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let Some(set) = unnamed_set(call)? else {
        return Ok(missing());
    };
    store::delete(call.run.state(), &set.name)?;
    Ok(Value::default())
}

/// The name of the set a call names: its `name=`, which SillyTavern reads
/// first although it declares no such argument, else its unnamed argument.
fn name_of(call: &Call<'_, '_>) -> Option<String> {
    let name = call
        .named
        .text("name")
        .unwrap_or_else(|| call.text().trim().to_owned());
    (!name.is_empty()).then_some(name)
}

/// The three switches of a set: whether a press sends what the reply holds,
/// whether it goes before what the input holds, and whether the input is
/// injected into the reply. One the call leaves out comes out off.
fn flags(call: &Call<'_, '_>, set: &mut Set) {
    for (name, field) in [
        ("nosend", &mut set.disable_send),
        ("before", &mut set.place_before_input),
        ("inject", &mut set.inject_input),
    ] {
        *field = call.named.text(name).is_some_and(|given| is_on(&given));
    }
}
