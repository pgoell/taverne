//! The two commands over an entry's timed effects.
//!
//! A timer belongs to the chat, not to the book, so it lives in
//! `chat_metadata.timedWorldInfo` beside
//! [the activation pass](crate::prompt::world_info::activation) that reads it
//! on the next prompt. How long a timer runs is the entry's own `sticky` or
//! `cooldown`, which these two only turn on and off, as SillyTavern's
//! `setTimedEffectCallback` says.
//!
//! SillyTavern's `effect=delay` reaches for a key its chat metadata never
//! holds, since a delay is read off the entry and the chat's length each turn;
//! it is refused here rather than written nowhere.

use serde_json::Value;

use super::site;
use crate::extensions::script::commands::{Act, Arg, Call, Command, is_off, is_on};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::Value as Piped;
use crate::prompt::world_info::activation::{kept_timer, set_kept_timer};
use crate::prompt::world_info::book::{Book, Entry, Group};
use crate::store::worlds::Worlds;

/// `/wi-set-timed-effect` and `/wi-get-timed-effect`.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["wi-set-timed-effect"],
        shape: Shape::WHOLE,
        named: &[
            Arg::text("file").needed(),
            Arg::text("uid").needed(),
            Arg::text("effect").needed().among(&["sticky", "cooldown"]),
        ],
        act: Act::Now(set),
    },
    Command {
        names: &["wi-get-timed-effect"],
        shape: Shape::WHOLE,
        named: &[
            Arg::text("file").needed(),
            Arg::text("effect").needed().among(&["sticky", "cooldown"]),
            Arg::text("format").among(&["boolean", "number"]),
        ],
        act: Act::Now(get),
    },
];

/// `/wi-set-timed-effect file=Atlas uid=0 effect=sticky on`: starts or drops
/// the timer for this chat. An entry the book does not hold, or one that asks
/// for no such timer, is left alone.
fn set(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let (book, effect) = asked(call)?;
    let Some(uid) = call.named.text("uid") else {
        return Err(Error::refused("/wi-set-timed-effect needs uid="));
    };
    let state = call.text();
    if !call.has_unnamed {
        return Err(Error::refused("/wi-set-timed-effect needs a new state"));
    }
    let Some(entry) = entry(call, &book, uid.trim())? else {
        return Ok(Piped::default());
    };
    if runs_for(&entry, &effect) == 0 {
        return Ok(Piped::default());
    }
    let messages = active_messages(call)?;
    let stored = site::metadata(call, site::TIMED)?.unwrap_or(Value::Null);
    let running = kept_timer(&stored, &book, &entry, &effect).is_some();
    let wanted = match state.trim().to_lowercase().as_str() {
        "" | "toggle" | "t" => !running,
        text if is_on(text) => true,
        text if is_off(text) => false,
        _ => running,
    };
    let Some(written) = set_kept_timer(&stored, &book, &entry, &effect, wanted, messages) else {
        return Ok(Piped::default());
    };
    site::set_metadata(call, site::TIMED, Some(written))?;
    Ok(Piped::default())
}

/// `/wi-get-timed-effect file=Atlas effect=sticky 0`: whether the timer is
/// running, or with `format=number` how many messages it has left.
fn get(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let (book, effect) = asked(call)?;
    let uid = call.text();
    let Some(entry) = entry(call, &book, uid.trim())? else {
        return Ok(Piped::default());
    };
    let messages = active_messages(call)?;
    let stored = site::metadata(call, site::TIMED)?.unwrap_or(Value::Null);
    let ends = kept_timer(&stored, &book, &entry, &effect);
    if call
        .named
        .text("format")
        .is_some_and(|form| form.trim().eq_ignore_ascii_case("number"))
    {
        let left = ends.map_or(0, |end| end.saturating_sub(messages));
        return Ok(Piped::Text(left.to_string()));
    }
    Ok(Piped::Text(ends.is_some().to_string()))
}

fn active_messages(call: &Call<'_, '_>) -> Result<usize, Error> {
    Ok(site::chat(call)?
        .messages()
        .filter(|message| !message.hidden())
        .count())
}

/// How many messages the entry asks this timer to run for.
fn runs_for(entry: &Entry, effect: &str) -> usize {
    match effect {
        "sticky" => entry.sticky,
        _ => entry.cooldown,
    }
}

/// The `file=` and `effect=` every call needs. `effect=` has to name a timer
/// the chat keeps.
fn asked(call: &Call<'_, '_>) -> Result<(String, String), Error> {
    let book = call
        .named
        .text("file")
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .ok_or_else(|| Error::refused("a lorebook name is needed in file="))?;
    let effect = call
        .named
        .text("effect")
        .map(|name| name.trim().to_lowercase())
        .ok_or_else(|| Error::refused("an effect is needed in effect="))?;
    if !["sticky", "cooldown"].contains(&effect.as_str()) {
        return Err(Error::refused(
            "effect must be sticky or cooldown; a delay is read off the entry each turn",
        ));
    }
    Ok((book, effect))
}

/// The entry of `uid` in the book, as the activation pass reads it, so that
/// the timer is hashed over the same fields the pass hashes.
fn entry(call: &Call<'_, '_>, book: &str, uid: &str) -> Result<Option<Entry>, Error> {
    let data = call.run.state().data().clone();
    let known = Worlds::new(&data).names().map_err(site::refused)?;
    if !known.iter().any(|held| held == book) {
        return Ok(None);
    }
    let loaded: Book = Worlds::new(&data)
        .load(book, Group::Chat)
        .map_err(site::refused)?;
    Ok(loaded
        .entries
        .into_iter()
        .find(|entry| entry.uid.to_string() == uid))
}
