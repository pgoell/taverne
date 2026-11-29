//! Running one quick reply: on its own for a trigger, or from inside a run
//! that called it.

use tracing::debug;

use super::sets::Found;
use crate::api::state::Shared;
use crate::script::commands::Call;
use crate::script::parse;
use crate::script::run::Site;
use crate::script::run::effect::{Abort, Sink};
use crate::script::run::error::Error;
use crate::script::run::value::Value;
use crate::script::session::Session;

/// Runs `found` in `site` with nobody watching, which is what a trigger's run
/// is, and answers whether it had a script to run.
///
/// The run makes its own scope, as `QuickReply.execute` does, and the run's
/// own `preventAutoExecute` is in force while it goes on, so a trigger it
/// sets off fires nothing.
pub(super) async fn alone(state: &Shared, site: &Site, found: &Found) -> Result<bool, Error> {
    let Some(script) = script_of(found) else {
        debug!(quick_reply = %found.source(), "no script to run");
        return Ok(false);
    };
    let _held = state
        .quick_replies()
        .hold(site, found.reply.prevent_auto_execute);
    let mut session = Session::in_chat(state, site).map_err(refused)?;
    let ended = session
        .scoped(
            script,
            arguments(Vec::new()),
            &Sink::detached(),
            Abort::default(),
        )
        .await;
    session.keep().map_err(refused)?;
    ended.map(|_pipe| true)
}

/// What opening or saving the chat said, as the run that failed reports it.
fn refused(problem: crate::api::error::Error) -> Error {
    Error::refused(problem.to_string())
}

/// Runs `found` from inside the run `call` belongs to: in a scope of its own
/// with no parent, with `args` as its `arg::<key>` macros, and the pipe it
/// leaves as the calling command's value.
pub(crate) async fn inside(
    call: &mut Call<'_, '_>,
    found: &Found,
    args: Vec<(String, Value)>,
) -> Result<Value, Error> {
    let Some(script) = script_of(found) else {
        return Err(Error::refused(format!(
            "the quick reply \"{}\" holds a message for the chat input rather than a script, which the server cannot send",
            found.source()
        )));
    };
    let closure = parse::parse(script, call.flags, call.run.registry())?;
    let state = call.run.state().clone();
    let site = call.run.site().clone();
    let _held = state
        .quick_replies()
        .hold(&site, found.reply.prevent_auto_execute);
    let finished = call
        .run
        .call(closure.into(), None, Vec::new(), arguments(args))
        .await?;
    Ok(finished.pipe)
}

/// The script a quick reply runs, or `None` when it holds none.
///
/// SillyTavern runs the message as a script when it starts with `/` and the
/// set sends rather than only filling the input; anything else it types into
/// the chat input box and sends from there
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/quick-reply/src/QuickReplySet.js#L163>),
/// which is the client's input box and not the server's to fill.
fn script_of(found: &Found) -> Option<&str> {
    if found.disable_send || !found.reply.message.starts_with('/') {
        return None;
    }
    Some(&found.reply.message)
}

/// The scope macros a quick reply's script reads: one `arg::<key>` per
/// argument it was given, and an empty `arg::*` under them all, so that an
/// `{{arg::name}}` it was given nothing for reads empty
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/quick-reply/src/QuickReply.js#L1880>).
fn arguments(args: Vec<(String, Value)>) -> Vec<(String, Value)> {
    let mut macros: Vec<(String, Value)> = args
        .into_iter()
        .filter(|(key, _)| !key.starts_with('_'))
        .map(|(key, value)| (format!("arg::{key}"), value))
        .collect();
    macros.push(("arg::*".to_owned(), Value::default()));
    macros
}
