use super::{change, read, warned};
use crate::api::routes::chats::now;
use crate::extensions::script::commands::{Act, Answer, Call, Command};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::value::{self, Value};
use crate::store::chats::ChatError;

/// The swipes of the last message, which is the only message SillyTavern's two
/// swipe commands reach
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/slash-commands.js#L4619>).
/// `/swipe` is not here: it may generate, so it belongs with the generation
/// commands.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["addswipe", "swipeadd"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Later(add),
    },
    Command {
        names: &["delswipe", "swipedel"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Later(remove),
    },
];

/// `/addswipe A second answer`: one more swipe on the last message, which goes
/// on showing the swipe it showed unless `switch=true`. Answers the new
/// swipe's index, counted from 0.
fn add<'f, 'c, 'r>(call: &'f mut Call<'c, 'r>) -> Answer<'f> {
    Box::pin(async move {
        let held = read(call.run)?;
        let Some(last) = held.len().checked_sub(1) else {
            return Ok(warned(call, "no messages to add swipes to").await);
        };
        let text = call.text();
        if text.is_empty() {
            return Ok(Value::default());
        }
        let Some(message) = held.message(last) else {
            return Ok(warned(call, "no messages to add swipes to").await);
        };
        if message.speaker().is_user() {
            return Ok(warned(call, "can't add swipes to user messages").await);
        }
        if message.hidden() {
            return Ok(warned(call, "can't add swipes to system messages").await);
        }
        let switch = call.named.is_on("switch");
        let added = change(call.run, |held| {
            let last = held.len().checked_sub(1).ok_or(ChatError::NoMessage(0))?;
            let added = held
                .add_swipe(last, &text, now())
                .ok_or(ChatError::NoSwipe(last))?;
            if switch && !held.pick_swipe(last, added) {
                return Err(ChatError::NoSwipe(last));
            }
            Ok(added)
        })?;
        Ok(Value::Text(added.to_string()))
    })
}

/// `/delswipe 2`: takes one swipe off the last message, counted from 1 as
/// SillyTavern counts it there, or the swipe on show when no number is given.
/// Answers the swipe shown afterwards, counted from 0.
fn remove<'f, 'c, 'r>(call: &'f mut Call<'c, 'r>) -> Answer<'f> {
    Box::pin(async move {
        let asked = call.text();
        let given = (!asked.is_empty()).then(|| value::number(&asked)).flatten();
        let gone = match given {
            None => None,
            Some(found) => match whole_place(found) {
                Some(place) => Some(place),
                None => return Ok(warned(call, "invalid swipe ID").await),
            },
        };
        let shown = change(call.run, |held| {
            let last = held.len().checked_sub(1).ok_or(ChatError::NoMessage(0))?;
            held.delete_swipe(last, gone)
                .ok_or(ChatError::NoSwipe(last))
        })?;
        Ok(Value::Text(shown.to_string()))
    })
}

/// The swipe a `/delswipe` argument names, counted from 0. SillyTavern refuses
/// anything but a whole number from 1 up.
fn whole_place(found: f64) -> Option<usize> {
    if found.trunc() != found || found < 1.0 {
        return None;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the value is whole and the subtraction keeps it inside usize"
    )]
    let whole = (found - 1.0) as u64;
    usize::try_from(whole).ok()
}
