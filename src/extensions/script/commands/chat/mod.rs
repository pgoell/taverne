//! The commands that read and write the chat a run belongs to.
//!
//! Of the 66 commands SillyTavern 1.19.0 registers over the open chat, these
//! are the ones that need the chat file, the chat's metadata or the two
//! variable stores and nothing else. Generation, the tokenizer and the
//! browser's own state are other groups.
//!
//! Every write goes through [`Chats`](crate::store::chats::Chats), so the
//! change feed `GET /api/events` publishes it, and every index is resolved
//! against the chat as it stands when the step runs, which is what SillyTavern
//! does and what a script that cuts and then edits depends on.

mod file;
mod messages;
mod send;
mod swipes;
mod vars;

use serde_json::Value as Json;

use super::{Arg, Call, Command};
use crate::api::routes::chats::now;
use crate::extensions::script::run::Runtime;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::{self, Value};
use crate::format::chat::{Chat, thumbnail_of};
use crate::store::chats::{ChatError, Folder};
use crate::store::index::CardEntry;
use crate::store::settings::personas;

/// Every group of the chat commands, which [`super::registry`] adds in one
/// call.
pub const GROUPS: &[&[Command]] = &[
    send::COMMANDS,
    messages::COMMANDS,
    swipes::COMMANDS,
    vars::COMMANDS,
    file::COMMANDS,
];

/// How many times a write reads the chat again after another writer got there
/// first. A script holds the only run of its chat, so a race is with a person
/// in another tab and goes away at once.
const TRIES: usize = 4;

/// The folder the run's chat lies in: the card's, or the one every group chat
/// shares.
pub(super) fn folder<'a>(run: &'a Runtime<'_>) -> Folder<'a> {
    match run.site().card.as_deref() {
        Some(card) => Folder::Card(card),
        None => Folder::Group,
    }
}

/// The chat as it stands now, which every command that reads it reads afresh.
fn read(run: &Runtime<'_>) -> Result<Chat, Error> {
    run.state()
        .chats()
        .read(folder(run), &run.site().chat)
        .map_err(refused)
}

/// Reads the chat, hands it to `edit`, and writes it back through the store.
/// A chat another writer changed in between is read again, so that the indices
/// `edit` resolves are the ones it writes against.
pub(super) fn change<T>(
    run: &Runtime<'_>,
    mut edit: impl FnMut(&mut Chat) -> Result<T, ChatError>,
) -> Result<T, Error> {
    let chats = run.state().chats();
    let folder = folder(run);
    let chat = &run.site().chat;
    for _again in 0..TRIES {
        let seen = chats.open(folder, chat).map_err(refused)?.revision;
        let made = chats.change(folder, chat, &seen, now(), &mut edit);
        if matches!(made, Err(ChatError::Stale(_))) {
            continue;
        }
        return made.map(|(answer, _revision)| answer).map_err(refused);
    }
    Err(Error::refused("the chat kept changing under the script"))
}

/// `system_message_types.NARRATOR` of
/// `public/scripts/system-messages.js`, which a narrator message carries in
/// `extra.type` and which both the sending and the reading commands read.
pub(super) const NARRATOR_TYPE: &str = "narrator";

/// `default_avatar` of SillyTavern's `public/script.js`, which a message shows
/// when the name it carries belongs to no card and no persona.
const DEFAULT_AVATAR: &str = "img/ai4.png";

/// Who a message is shown as: the name it carries and the two picture keys
/// `getNameAndAvatarForMessage` writes beside it
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/slash-commands.js#L5792>).
pub(super) struct Shown {
    /// The name the message carries: the card's nickname, else its name, where
    /// a card answers to it.
    pub name: String,
    /// `force_avatar`, the picture the client shows, or none where the chat's
    /// own character is speaking and needs none forced.
    pub force_avatar: Option<String>,
    /// `original_avatar`, the card file the picture came from, which is how a
    /// group chat tells which member spoke.
    pub original_avatar: Option<String>,
}

/// The card a name picks out. SillyTavern's `findChar` takes the card file of
/// that name, then the first card whose name matches, ignoring case
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/utils.js#L2707>).
/// Nicknames go around it: the chat's own character comes first, so that
/// `{{char}}` always finds it, and any other card's nickname comes last.
pub(super) fn card_named(run: &Runtime<'_>, name: &str) -> Option<CardEntry> {
    let cards = run.state().index().ok()?.characters().ok()?;
    let file = name.strip_suffix(".png").unwrap_or(name);
    let goes_by = |card: &&CardEntry| card.chat_name.eq_ignore_ascii_case(name);
    cards
        .iter()
        .filter(|card| run.site().card.as_ref() == Some(&card.stem))
        .find(goes_by)
        .or_else(|| cards.iter().find(|card| card.stem == file))
        .or_else(|| {
            cards
                .iter()
                .find(|card| card.name.eq_ignore_ascii_case(name))
        })
        .or_else(|| cards.iter().find(goes_by))
        .cloned()
}

/// How a message from a character is shown: no picture forced where the
/// speaker is the chat's own character, the card's picture where another card
/// answers to the name, and SillyTavern's default picture where none does.
/// `avatar` names a card to take the picture from instead of the speaker's.
fn as_character(run: &Runtime<'_>, name: &str, avatar: Option<&str>) -> Shown {
    let found = card_named(run, name);
    let picture = match avatar {
        Some(asked) => card_named(run, asked),
        None => found.clone(),
    };
    let named = found
        .as_ref()
        .map_or_else(|| name.to_owned(), |card| card.chat_name.clone());
    match picture {
        Some(card) if Some(card.stem.as_str()) == run.site().card.as_deref() => Shown {
            name: named,
            force_avatar: None,
            original_avatar: None,
        },
        Some(card) => {
            let file = format!("{}.png", card.stem);
            Shown {
                name: named,
                force_avatar: Some(thumbnail_of("avatar", &file)),
                original_avatar: Some(file),
            }
        }
        None => Shown {
            name: named,
            force_avatar: Some(DEFAULT_AVATAR.to_owned()),
            original_avatar: Some(DEFAULT_AVATAR.to_owned()),
        },
    }
}

/// How a message from the user is shown: the persona's name and picture where
/// a persona answers to the name, and SillyTavern's default picture where none
/// does.
fn as_persona(run: &Runtime<'_>, name: &str) -> Shown {
    let found = run.state().settings().ok().and_then(|settings| {
        personas::all(&settings)
            .into_iter()
            .find(|persona| persona.name.eq_ignore_ascii_case(name))
    });
    match found {
        Some(persona) => Shown {
            name: persona.name,
            force_avatar: Some(thumbnail_of("persona", &persona.avatar)),
            original_avatar: Some(persona.avatar),
        },
        None => Shown {
            name: name.to_owned(),
            force_avatar: Some(DEFAULT_AVATAR.to_owned()),
            original_avatar: Some(DEFAULT_AVATAR.to_owned()),
        },
    }
}

/// Why a command that reached the chats store refused.
fn refused(error: ChatError) -> Error {
    Error::refused(error.to_string())
}

/// What a command answers where SillyTavern warns and carries on: the empty
/// string, with the warning sent on for the client to show.
async fn warned(call: &mut Call<'_, '_>, text: &str) -> Value {
    let _reader = call.run.sink().say(text.to_owned()).await;
    Value::default()
}

/// The place in the chat an `at=` argument names, counted as SillyTavern's own
/// `insertAt` counts it: a negative value counts back from the end the way a
/// depth does, so `-1` names the place before the last message, and `-0` names
/// the end itself. `None` where the argument names no place the chat has, in
/// which case SillyTavern appends.
fn place(at: Option<&str>, len: usize) -> Option<usize> {
    let found = value::number(at?)?;
    let offset = whole(found)?;
    let index = if found.is_sign_negative() {
        i64::try_from(len).ok()?.checked_add(offset)?
    } else {
        offset
    };
    usize::try_from(index).ok().filter(|&index| index <= len)
}

/// The message an `at=` argument names for a command that changes one, where
/// no argument names the last message, as SillyTavern's `modifyAt` resolves it.
fn message_at(at: Option<&str>, len: usize) -> Option<usize> {
    let Some(at) = at else {
        return len.checked_sub(1);
    };
    let found = value::number(at)?;
    let offset = whole(found)?;
    let index = if found.is_sign_negative() {
        i64::try_from(len).ok()?.checked_add(offset)?
    } else {
        offset
    };
    usize::try_from(index).ok().filter(|&index| index < len)
}

/// SillyTavern's `stringToRange` in `public/scripts/utils.js`: `n` or
/// `start-end`, both ends inside, and nothing at all where either end is no
/// number, they are the wrong way round, or one falls outside the chat.
fn range(text: &str, len: usize) -> Option<(usize, usize)> {
    let last = i64::try_from(len.checked_sub(1)?).ok()?;
    let (start, end) = match text.split_once('-') {
        Some((head, tail)) => (digits(head)?, digits(tail)?),
        None => {
            let only = digits(text)?;
            (only, only)
        }
    };
    if start > end || start < 0 || end > last {
        return None;
    }
    Some((usize::try_from(start).ok()?, usize::try_from(end).ok()?))
}

/// The range a command with no unnamed argument works on, which is the last
/// message alone.
fn range_or_last(text: Option<&str>, len: usize) -> Option<(usize, usize)> {
    match text {
        Some(text) => range(text, len),
        None => {
            let last = len.checked_sub(1)?;
            Some((last, last))
        }
    }
}

/// JavaScript's `parseInt(text, 10)`: the space before a number is ignored, a
/// sign may lead, the digits stop at the first character that is none, and
/// text holding no digits at all is `NaN`.
fn digits(text: &str) -> Option<i64> {
    let text = text.trim_start();
    let (sign, body) = match text.strip_prefix('-') {
        Some(body) => (-1, body),
        None => (1, text.strip_prefix('+').unwrap_or(text)),
    };
    let taken: String = body.chars().take_while(char::is_ascii_digit).collect();
    taken.parse::<i64>().ok().map(|found| sign * found)
}

/// A number as JavaScript reads it where a place in a list is wanted, cut
/// towards zero as `Array.prototype.splice` cuts it.
fn whole(found: f64) -> Option<i64> {
    let cut = found.trunc();
    if !cut.is_finite() || cut.abs() > 9_007_199_254_740_992.0 {
        return None;
    }
    Some(cut as i64)
}

const RETURN: Arg = Arg::text("return").among(&[
    "pipe",
    "object",
    "none",
    "console",
    "popup-html",
    "popup-text",
    "chat-html",
    "chat-text",
    "toast-html",
    "toast-text",
]);

/// SillyTavern's `slashCommandReturnHelper.doReturn`
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/slash-commands/SlashCommandReturnHelper.js#L49>):
/// `pipe` hands the text on, `object` the value as JSON, `none` and `console`
/// nothing, and the forms that show something ask the client to show it and
/// answer the empty string.
async fn returned(
    call: &mut Call<'_, '_>,
    default: &str,
    text: String,
    object: &Json,
) -> Result<Value, Error> {
    let kind = call
        .named
        .text("return")
        .unwrap_or_else(|| default.to_owned());
    match kind.as_str() {
        "pipe" => Ok(Value::Text(text)),
        "object" => Ok(Value::Text(object.to_string())),
        "none" | "console" => Ok(Value::default()),
        "popup-html" | "popup-text" | "chat-html" | "chat-text" | "toast-html" | "toast-text" => {
            let shown = serde_json::json!({ "as": kind, "text": text });
            let _reader = call.run.sink().ask(&call.name, shown).await;
            Ok(Value::default())
        }
        other => Err(Error::refused(format!("unknown return type: {other}"))),
    }
}
