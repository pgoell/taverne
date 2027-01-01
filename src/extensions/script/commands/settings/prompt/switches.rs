use serde_json::Value as Json;

use super::super::{
    Command, POWER_USER, change, given, set_flag, settings, switch, text_at, text_field,
};
use crate::extensions::script::commands::{Act, Arg, Call, Kind};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::Value;

/// Whether instruct mode is on.
const INSTRUCT: [&str; 3] = [POWER_USER, "instruct", "enabled"];

/// Whether the system prompt is on.
const SYSPROMPT: [&str; 3] = [POWER_USER, "sysprompt", "enabled"];

/// "Start reply with": the text the prompt makes the reply begin with.
const REPLY_BIAS: [&str; 2] = [POWER_USER, "user_prompt_bias"];

/// The user's own stopping strings, a JSON array kept as one string.
const STOP_STRINGS: [&str; 2] = [POWER_USER, "custom_stopping_strings"];

/// The switches and texts the prompt settings hold beside the templates.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["instruct-on"],
        shape: Shape::NONE,
        named: &[],
        act: Act::Now(instruct_on),
    },
    Command {
        names: &["instruct-off"],
        shape: Shape::NONE,
        named: &[],
        act: Act::Now(instruct_off),
    },
    Command {
        names: &["instruct-state", "instruct-toggle"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(instruct_state),
    },
    Command {
        names: &["sysprompt-on", "sysprompt-enable"],
        shape: Shape::NONE,
        named: &[],
        act: Act::Now(sysprompt_on),
    },
    Command {
        names: &["sysprompt-off", "sysprompt-disable"],
        shape: Shape::NONE,
        named: &[],
        act: Act::Now(sysprompt_off),
    },
    Command {
        names: &["sysprompt-state", "sysprompt-toggle"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(sysprompt_state),
    },
    Command {
        names: &["start-reply-with"],
        shape: Shape::WHOLE,
        named: &[Arg::text("force").of(Kind::Bool)],
        act: Act::Now(start_reply_with),
    },
    Command {
        names: &[
            "stop-strings",
            "stopping-strings",
            "custom-stopping-strings",
            "custom-stop-strings",
        ],
        shape: Shape::WHOLE,
        named: &[Arg::text("force").of(Kind::Bool)],
        act: Act::Now(stop_strings),
    },
];

fn instruct_on(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    set_flag(call, &INSTRUCT, true)
}

fn instruct_off(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    set_flag(call, &INSTRUCT, false)
}

/// `/instruct-state` answers whether instruct mode is on, and sets it when
/// given an argument.
fn instruct_state(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    switch(call, &INSTRUCT, false)
}

fn sysprompt_on(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    set_flag(call, &SYSPROMPT, true)
}

fn sysprompt_off(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    set_flag(call, &SYSPROMPT, false)
}

/// `/sysprompt-state` answers whether the system prompt is on, and sets it
/// when given an argument.
fn sysprompt_state(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    switch(call, &SYSPROMPT, false)
}

/// `/start-reply-with text` sets the text the reply begins with, and with no
/// text answers the one in force. `force=on` sets the empty text.
fn start_reply_with(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    text_field(call, &REPLY_BIAS)
}

/// `/stop-strings ["a","b"]` sets the user's stopping strings, and with
/// nothing answers the list in force. The argument is a JSON array, as
/// SillyTavern keeps the setting, and `force=on` with nothing empties it.
fn stop_strings(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let wanted = match given(call) {
        Some(wanted) => wanted,
        None if call.named.is_on("force") => "[]".to_owned(),
        None => return Ok(Value::Text(text_at(&settings(call)?, &STOP_STRINGS))),
    };
    let Ok(Json::Array(items)) = serde_json::from_str::<Json>(wanted.trim()) else {
        return Err(Error::refused(
            "the value must be a JSON array of strings, such as [\"stop\"]",
        ));
    };
    let stops: Vec<Json> = items
        .iter()
        .map(|item| Json::from(crate::extensions::script::run::value::from_json(item)))
        .collect();
    let written = Json::Array(stops).to_string();
    let kept = written.clone();
    change(call, |settings| {
        settings.set(&STOP_STRINGS, Json::from(kept.as_str()));
        Ok(())
    })?;
    Ok(Value::Text(written))
}
