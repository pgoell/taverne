//! The commands that ask the model.
//!
//! Each goes through the turn, the provider and the saving a reply over HTTP
//! goes through, so `/trigger` writes what the reply route writes and the
//! other devices watch it arrive over the change feed. `/gen`, `/ask` and
//! `/sysgen` ask with the chat as context; `/genraw` and `/profile-genstream`
//! ask with no chat behind them at all. `/imagine` asks twice: once for the
//! prompt and once for the picture.
//!
//! Two kinds of argument are taken and do nothing, because they do nothing on
//! a server either. `lock` locks SillyTavern's input box while the model
//! answers. `as`, `instruct` and `name` shape an instruct-mode text
//! completion prompt, which SillyTavern's own chat completion path goes
//! without (`createRawPrompt` and `quietName` in `public/script.js`); `name`
//! still picks the character that answers when it names a card, which is what
//! `/gen name=` does with `forceChId`.

mod chat;
mod extensions;
mod picture;
mod quiet;
mod raw;

use super::chat::card_named;
use super::{Arg, Call, Command, Kind as ArgKind};
use crate::api::error::Error as ApiError;
use crate::api::routes::chats::reply::{Answered, Asking, Kind};
use crate::extensions::script::run::error::Error;

const LENGTH: Arg = Arg::text("length").of(ArgKind::Number);
const STOP: Arg = Arg::text("stop").of(ArgKind::List);
const TRIM: Arg = Arg::text("trim").of(ArgKind::Bool);

/// Every group of the generation commands, which [`super::registry`] adds in
/// one call.
pub const GROUPS: &[&[Command]] = &[
    chat::COMMANDS,
    extensions::COMMANDS,
    picture::COMMANDS,
    quiet::COMMANDS,
    raw::COMMANDS,
];

/// The card and the chat the run belongs to. A group chat has no card of its
/// own, and a group's replies do not reach a script yet.
fn site(call: &Call<'_, '_>) -> Result<(String, String), Error> {
    let site = call.run.site();
    let card = site.card.clone().ok_or_else(|| {
        Error::refused("a generation needs a chat of one character's, not a group's")
    })?;
    Ok((card, site.chat.clone()))
}

/// What a generation of `kind` over the run's chat asks for, built with the
/// run's own variables so that a `/setvar` it made is in the prompt.
fn asking(call: &mut Call<'_, '_>, kind: Kind) -> Result<Asking, Error> {
    let (card, chat) = site(call)?;
    let mut asking = Asking::new(&card, &chat, kind);
    asking.variables = Some(call.run.variables().clone());
    Ok(asking)
}

/// Takes back what the prompt's macros wrote, so the run goes on with the
/// variables the generation left and saves those when it ends.
fn taken(call: &mut Call<'_, '_>, answered: Answered) -> Result<String, Error> {
    *call.run.variables() = answered.variables;
    match answered.error {
        Some(failed) => Err(refused(failed)),
        None => Ok(answered.text),
    }
}

/// What a command answers when the generation failed.
fn refused(failed: ApiError) -> Error {
    Error::refused(failed.to_string())
}

/// `length=`: the tokens the reply may run to, over the preset's. A value
/// that is no count at all leaves the preset's, as SillyTavern's
/// `Number(...) || 0` does.
fn length(call: &Call<'_, '_>) -> Option<u32> {
    call.named
        .text("length")?
        .trim()
        .parse()
        .ok()
        .filter(|&tokens| tokens > 0)
}

/// `stop=`: the stop strings this one request carries, besides the preset's,
/// as the JSON list SillyTavern's `setEphemeralStopStrings` reads. Anything
/// that is no list of strings adds none, as its own `catch` leaves it.
fn stops(call: &Call<'_, '_>) -> Vec<String> {
    let Some(given) = call.named.text("stop") else {
        return Vec::new();
    };
    serde_json::from_str(&given).unwrap_or_default()
}

/// The card file `name=` names, when it names one. SillyTavern looks the name up
/// among the characters and falls back to using it as a name in the prompt,
/// which a chat completion prompt has no place for.
fn speaker(call: &Call<'_, '_>) -> Option<String> {
    let name = call.named.text("name")?;
    card_named(call.run, name.trim()).map(|card| card.stem)
}
