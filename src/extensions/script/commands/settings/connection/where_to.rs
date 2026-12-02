use serde_json::Value as Json;

use super::super::{Command, change, given, matched, settings, text_at};
use crate::extensions::script::commands::{Act, Call};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::Value;
use crate::store::data_dir::Kind;
use crate::store::settings::profiles::target::Target;

/// Which API the server generates through, the model and the address under
/// it, and the preset it generates with.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["api"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(api),
    },
    Command {
        names: &["api-url", "server"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(api_url),
    },
    Command {
        names: &["model"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(model),
    },
    Command {
        names: &["preset"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(preset),
    },
];

/// `/api openrouter` switches which API the server generates through, and
/// with nothing answers the one in force. A name no API answers to is turned
/// down, as SillyTavern's is.
fn api(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let Some(wanted) = given(call) else {
        let held = Target::in_force(&settings(call)?);
        return Ok(Value::Text(
            held.as_ref().map(Target::api).unwrap_or_default(),
        ));
    };
    let wanted = wanted.trim().to_lowercase();
    let Some(target) = Target::named(&wanted) else {
        return Err(Error::refused(format!("{wanted:?} is no API")));
    };
    let answered = target.api();
    change(call, |settings| {
        target.select(settings);
        Ok(())
    })?;
    Ok(Value::Text(answered))
}

/// `/api-url http://…` sets the address of the API in force, and with
/// nothing answers it. An API that keeps no address of its own, such as
/// KoboldAI or a chat completion source other than the user's own, is turned
/// down.
fn api_url(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    at(call, Target::url_path, "address")
}

/// `/model gpt-4` sets the model of the API in force, and with nothing
/// answers it. An API whose model travels in a preset of its own is turned
/// down.
fn model(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    at(call, Target::model_path, "model")
}

/// Reads or sets the text the API in force keeps at `path`, which is how
/// `/model` and `/api-url` differ only in which path they ask it for.
fn at(
    call: &mut Call<'_, '_>,
    path: fn(&Target) -> Option<Vec<String>>,
    what: &str,
) -> Result<Value, Error> {
    let held = settings(call)?;
    let Some(target) = Target::in_force(&held) else {
        return Err(Error::refused("no API is chosen: pick one with /api"));
    };
    let Some(path) = path(&target) else {
        return Err(Error::refused(format!(
            "the {} API keeps no {what} of its own",
            target.api()
        )));
    };
    let steps: Vec<&str> = path.iter().map(String::as_str).collect();
    let Some(wanted) = given(call) else {
        return Ok(Value::Text(text_at(&held, &steps)));
    };
    change(call, |settings| {
        let steps: Vec<&str> = path.iter().map(String::as_str).collect();
        settings.set(&steps, Json::from(wanted.as_str()));
        Ok(())
    })?;
    Ok(Value::Text(wanted))
}

/// `/preset Default` selects the chat completion preset the next prompt is
/// built with, and with nothing answers the one selected. A name the folder
/// does not hold leaves the selection as it was and answers it, as
/// SillyTavern's does.
///
/// taverne generates through chat completion, so this is the chat completion
/// preset whatever API the settings name.
fn preset(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let selected =
        || -> Result<String, Error> { Ok(settings(call)?.preset().unwrap_or_default().to_owned()) };
    let Some(wanted) = given(call) else {
        return Ok(Value::Text(selected()?));
    };
    let data = call.run.state().data();
    let Some(found) = matched(data, Kind::OpenAiSettings, wanted.trim()) else {
        return Ok(Value::Text(selected()?));
    };
    change(call, |settings| {
        settings.set_preset(&found);
        Ok(())
    })?;
    Ok(Value::Text(found))
}
