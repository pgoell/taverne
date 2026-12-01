//! The commands only a browser can run.
//!
//! Of the 293 commands SillyTavern 1.19.0 registers, these 34 do something no
//! server can do: a toast, a dialog, the clipboard, a panel, the theme, or
//! moving the view to another chat. The runtime stays here for all of them. It
//! sends an [`Effect`](crate::extensions::script::run::effect::Effect) naming the command
//! and what it was given, and for the nine that return something only the
//! browser knows it suspends the run until the client answers
//! (`docs/stscript/commands/client.md`).
//!
//! Every effect carries the same `data`: `named` holds the `key=value`
//! arguments as the runtime resolved them, and `unnamed` the rest of the
//! command's text. One shape serves every command, so a client command the
//! server adds later needs no new event and no new field.

mod table;

use std::time::Duration;

use serde_json::{Map, Value as Json};

use super::{Answer, Call, Command};
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::Value;

/// Every group of the client commands, which [`super::registry`] adds in one
/// call.
pub const GROUPS: &[&[Command]] = &[table::COMMANDS];

/// How long a suspended run waits for an answer before it gives up.
///
/// A dialog the user never closes is a real case rather than a bug, so the
/// wait is bounded: the run would otherwise hold the chat's one script slot
/// until the tab is closed.
const DEADLINE: Duration = Duration::from_secs(600);

/// What an effect tells the client: the arguments the command was given, with
/// every macro already resolved.
fn asked(call: &Call<'_, '_>) -> Json {
    let named: Map<String, Json> = call
        .named
        .all()
        .iter()
        .map(|(name, value)| (name.clone(), Json::from(value.text())))
        .collect();
    Json::Object(Map::from_iter([
        ("named".to_owned(), Json::Object(named)),
        ("unnamed".to_owned(), Json::from(call.text())),
    ]))
}

/// The name the effect names the command by: the one it is registered under,
/// so a client keys on `echo` whether the script wrote `/echo` or an alias.
fn named_as(call: &Call<'_, '_>) -> &'static str {
    call.run
        .registry()
        .look_up(&call.name)
        .map_or("", Command::name)
}

/// Why a run ends when the client it asked has gone: the reason the route
/// gave, else that the reader left.
fn gone(call: &Call<'_, '_>) -> Error {
    call.run.abort().failure().unwrap_or(Error::Aborted {
        reason: "the script's reader went away".to_owned(),
        quiet: true,
    })
}

/// Asks the client to do something and hands the next command what it
/// answered, which is the only value the server cannot work out itself.
fn ask<'f>(call: &'f mut Call<'_, '_>) -> Answer<'f> {
    let command = named_as(call);
    let data = asked(call);
    Box::pin(async move {
        let asking = call.run.sink().ask(command, data);
        match tokio::time::timeout(DEADLINE, asking).await {
            Ok(Ok(answered)) => Ok(Value::Text(answered)),
            Ok(Err(_gone)) => Err(gone(call)),
            Err(_elapsed) => Err(Error::refused(format!(
                "nothing answered /{command} in {} seconds",
                DEADLINE.as_secs()
            ))),
        }
    })
}

/// Tells the client to do something and hands the next command the text the
/// command was given, which is what SillyTavern's `/echo`, `/go` and `/theme`
/// return.
fn tell<'f>(call: &'f mut Call<'_, '_>) -> Answer<'f> {
    let command = named_as(call);
    let data = asked(call);
    Box::pin(async move {
        let text = call.text();
        match call.run.sink().effect(command, data).await {
            Ok(()) => Ok(Value::Text(text)),
            Err(_gone) => Err(gone(call)),
        }
    })
}

/// Tells the client to do something and hands the next command nothing, which
/// is what the commands that only change what is on screen return.
fn quiet<'f>(call: &'f mut Call<'_, '_>) -> Answer<'f> {
    let command = named_as(call);
    let data = asked(call);
    Box::pin(async move {
        match call.run.sink().effect(command, data).await {
            Ok(()) => Ok(Value::default()),
            Err(_gone) => Err(gone(call)),
        }
    })
}

/// `/loader-wrap {: … :}`: tells the client an overlay is wanted, runs the
/// closure, and hands on what the closure left in the pipe.
///
/// The effect goes out before the closure runs, so the overlay is up while it
/// does. Nothing waits on the client, which is why the closure's own commands
/// still reach it in order.
fn wrap<'f>(call: &'f mut Call<'_, '_>) -> Answer<'f> {
    let command = named_as(call);
    let data = asked(call);
    Box::pin(async move {
        if call.run.sink().effect(command, data).await.is_err() {
            return Err(gone(call));
        }
        let closure = call.first();
        if closure.as_closure().is_none() {
            return Ok(Value::default());
        }
        Ok(call.enter(&closure, Vec::new(), Vec::new()).await?.pipe)
    })
}
