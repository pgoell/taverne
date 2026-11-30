//! What a picture is of, before the prefixes go round it: the text the
//! request carries, the chat's last message, or what the model writes when
//! asked with the mode's template, as SillyTavern's `getPrompt` picks between
//! them.

use super::macros;
use crate::api::error::{Code, Error};
use crate::api::routes::chats::reply::{Asking, Kind, generate};
use crate::api::state::Shared;
use crate::extensions::sd::mode::Mode;
use crate::extensions::sd::prompt::{self, Prefixes};
use crate::extensions::sd::settings::{self as held, Drawing};
use crate::format::card::Card;
use crate::format::chat::Chat;

/// The macro a free prompt holds where the character's own prefix goes.
const CHAR_PREFIX: &str = "{{charPrefix}}";

/// The prompt for one picture, and what it asks to keep out.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Subject {
    /// The prompt, which the prefixes then go round. The message carries this
    /// as its `title`, as SillyTavern's own does.
    pub text: String,
    /// What to keep out besides the settings' negative prompt, which a free
    /// prompt's character prefix brings in.
    pub negative: String,
}

/// The subject `mode` draws, `asked` being the request's own `text` and
/// `card` the card's file name.
///
/// `at` carries the card and the chat the draw already read, so that one draw
/// reads each once however its mode works them out.
pub(super) async fn of(
    shared: &Shared,
    mode: Mode,
    asked: &str,
    card: &str,
    at: &macros::Where<'_>,
    drawing: &Drawing,
) -> Result<Subject, Error> {
    match mode {
        Mode::Free => free(shared, asked, card),
        Mode::RawLast => raw_last(asked, at.card, at.chat, drawing),
        mode => written(shared, mode, card, at.chat_id, drawing).await,
    }
}

/// A free prompt: the text as it was typed, with the character's own prefix
/// put in for `{{charPrefix}}` and for a leading `char`, which also brings
/// that character's negative prompt in.
///
/// Free mode leaves the character's prefix off the prefixes themselves, so a
/// prompt that asks for it by name is the one place it is read, which is why
/// the prefixes are read here as [`Mode::Character`] rather than as this mode.
///
/// SillyTavern leaves a comma after the prefix it puts in for a leading
/// `char`; taverne does not, which changes nothing once the prefixes are
/// joined.
fn free(shared: &Shared, asked: &str, card: &str) -> Result<Subject, Error> {
    let typed = asked.trim();
    if typed.is_empty() {
        return Err(Error::new(
            Code::BadRequest,
            "a free prompt needs the prompt in `text`",
        ));
    }
    let settings = shared.settings()?;
    let own = held::prefixes(&settings, Mode::Character, card);
    let Prefixes {
        character,
        character_negative,
        ..
    } = own;
    let (text, used) = expanded(typed, &character);
    Ok(Subject {
        text,
        negative: if used {
            character_negative
        } else {
            String::new()
        },
    })
}

/// `typed` with the character's prefix put in wherever it is asked for, and
/// whether it was asked for at all.
fn expanded(typed: &str, character: &str) -> (String, bool) {
    let leading = ["char ", "char,"].into_iter().find(|start| {
        typed
            .get(..start.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(start))
    });
    let (rest, at_start) = match leading {
        Some(start) => (typed[start.len() - 1..].to_owned(), true),
        None => (typed.to_owned(), false),
    };
    let asked = at_start || rest.contains(CHAR_PREFIX);
    let text = if at_start {
        format!("{character}{rest}")
    } else {
        rest.replace(CHAR_PREFIX, character)
    };
    (text.trim().to_owned(), asked && !character.is_empty())
}

/// The last message as the prompt: the one the request carries, or the chat's
/// last message that is not hidden, weighted against the card's scenario and
/// description as SillyTavern's `getRawLastMessage` weights them.
fn raw_last(asked: &str, held: &Card, chat: &Chat, drawing: &Drawing) -> Result<Subject, Error> {
    if !asked.trim().is_empty() {
        return Ok(Subject {
            text: asked.to_owned(),
            negative: String::new(),
        });
    }
    let last = last_shown(chat).ok_or_else(|| {
        Error::new(
            Code::BadRequest,
            "the chat has no message to draw: every one of them is hidden",
        )
    })?;
    let fields = (held.scenario.as_str(), held.description.as_str());
    Ok(Subject {
        text: prompt::raw_last(&last, Some(fields), drawing.minimal),
        negative: String::new(),
    })
}

/// The text of the chat's last message that is not hidden.
fn last_shown(chat: &Chat) -> Option<String> {
    (0..chat.len()).rev().find_map(|index| {
        chat.message(index)
            .filter(|message| !message.hidden())
            .map(|message| message.text().to_owned())
    })
}

/// The prompt the model writes: a quiet generation with the mode's template,
/// cut down to a comma-separated list.
///
/// It runs aside, so a picture, which is slow, leaves the chat's reply slot
/// free and keeps nothing of its own: a drawing moves no world info timer and
/// writes no variable.
async fn written(
    shared: &Shared,
    mode: Mode,
    card: &str,
    chat: &str,
    drawing: &Drawing,
) -> Result<Subject, Error> {
    let settings = shared.settings()?;
    let template = held::template(&settings, &mode.number().to_string());
    if template.trim().is_empty() {
        return Err(Error::new(
            Code::BadRequest,
            "this mode has no prompt template: set one in the image settings",
        ));
    }
    let mut asking = Asking::new(card, chat, Kind::Quiet);
    asking.instruction = template;
    asking.aside = true;
    let answered = generate(shared, asking).await?;
    if let Some(failed) = answered.error {
        return Err(failed);
    }
    let text = prompt::clean(&answered.text, drawing.minimal);
    if text.is_empty() {
        return Err(Error::new(
            Code::BadRequest,
            "the model wrote no prompt for the picture: try again",
        ));
    }
    Ok(Subject {
        text,
        negative: String::new(),
    })
}
