//! The twenty commands over the quick reply data.
//!
//! SillyTavern registers them in `SlashCommandHandler.init` and does the work
//! in `QuickReplyApi`
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/quick-reply/src/SlashCommandHandler.js>).
//! A set is a file of the `QuickReplies` folder and the three lists of sets a
//! chat has in play live in `settings.json` and in the chat's own metadata, so
//! every command here goes through the store that owns the file and a write
//! lands on the change feed.
//!
//! Two things a browser does that a server cannot. SillyTavern shows a toast
//! for a set or a reply it did not find and the command answers the empty
//! string, which is what a command answers here, while an argument its parser
//! refuses before the command runs refuses the run. And a quick reply whose
//! message is no script goes into the chat input box, which only the client
//! has, so running one is refused.
//!
//! Two deviations, both over an argument its command does not declare.
//! `/qr-update` reads `args.automationId` and writes `''` where it was not
//! given, which wipes the automation id of every reply it touches; an
//! `automationId=` left out leaves the id alone here. `/qr-set-create` and
//! `/qr-set-update` read `args.name` over their unnamed argument, which is
//! kept.

mod context;
mod lists;
mod replies;
mod running;
mod sets;

use super::sets as store;
use crate::extensions::script::commands::{Arg, Call, Command, Kind, is_on};
use crate::extensions::script::run::Site;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::Value;
use crate::format::quick_reply::Set;

/// Every group of the quick reply commands, which [`super::registry`] adds in
/// one call.
pub const GROUPS: &[&[Command]] = &[
    running::COMMANDS,
    replies::COMMANDS,
    sets::COMMANDS,
    lists::COMMANDS,
    context::COMMANDS,
];

/// The booleans SillyTavern's `isTrueBoolean` and `isFalseBoolean` read.
pub(super) const SWITCH: &[&str] = &["true", "false"];

/// `set=`: the set the command works on. Every command that takes one
/// requires it, as [`named_set`] refuses a call without it.
pub(super) const SET: Arg = Arg::text("set").needed();

/// `label=`: which quick reply of the set, by the text on its button.
pub(super) const LABEL: Arg = Arg::text("label");

/// `id=`: which quick reply of the set, by the number it carries, which wins
/// over `label=`.
pub(super) const ID: Arg = Arg::text("id").of(Kind::Number);

/// One of the switches a quick reply or a set carries, as the command input
/// completes it.
pub(super) const fn switch(name: &'static str) -> Arg {
    Arg::text(name).of(Kind::Bool).among(SWITCH)
}

/// Which chat the run belongs to, which the chat's own set list lives in.
fn site(call: &Call<'_, '_>) -> Site {
    call.run.site().clone()
}

/// The set a `set=` argument names.
///
/// `set=` is required of every command that takes it, so a call without one
/// refuses the run; a name no file carries answers `None`, SillyTavern's
/// missing-set toast.
fn named_set(call: &Call<'_, '_>) -> Result<Option<Set>, Error> {
    let Some(name) = call.named.text("set") else {
        return Err(Error::refused(format!("/{} needs set=", call.name)));
    };
    store::read(call.run.state(), &name)
}

/// The set an unnamed argument names, for the commands that take the name
/// there.
fn unnamed_set(call: &Call<'_, '_>) -> Result<Option<Set>, Error> {
    let name = call.text();
    let name = name.trim();
    if name.is_empty() {
        return Err(Error::refused(format!(
            "/{} needs the name of a set",
            call.name
        )));
    }
    store::read(call.run.state(), name)
}

/// The place in `set` of the reply the call names: the reply whose `id=` it
/// is, else the reply carrying `label=`, else the one carrying `fallback`,
/// which is the unnamed argument of the commands that read a label there.
///
/// An `id=` that is no whole number names no reply, as `Number("x")` leaves
/// SillyTavern comparing against `NaN`.
fn place(call: &Call<'_, '_>, set: &Set, fallback: Option<&str>) -> Option<usize> {
    if let Some(given) = call.named.text("id") {
        let id = given.trim().parse::<i64>().ok()?;
        return store::place(set, None, Some(id));
    }
    let label = call
        .named
        .text("label")
        .or_else(|| fallback.map(str::to_owned))?;
    store::place(set, Some(&label), None)
}

/// A flag a command sets, `None` where the call left it out, which is what
/// `/qr-update` leaves alone.
fn flag(call: &Call<'_, '_>, name: &str) -> Option<bool> {
    call.named.text(name).map(|given| is_on(&given))
}

/// Writes the set back and answers the empty string, which is what every
/// command that changes one answers.
fn written(call: &Call<'_, '_>, set: &Set) -> Result<Value, Error> {
    store::save(call.run.state(), set)?;
    Ok(Value::default())
}

/// What a command answers for a set or a reply it did not find: the empty
/// string, which is what SillyTavern's own toast leaves in the pipe.
fn missing() -> Value {
    Value::default()
}
