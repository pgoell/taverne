use serde_json::Value as Json;

use super::{
    NARRATOR_TYPE, as_character, as_persona, change, message_at, range, range_or_last, read, warned,
};
use crate::extensions::script::commands::{Act, Answer, Arg, Call, Command, Kind};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::Value;
use crate::format::chat::Chat;
use crate::store::chats::ChatError;

/// The commands that read and change the messages already in the chat.
///
/// Each takes its indices against the chat as it stands when the step runs,
/// because a script that cuts and then edits has moved every index after the
/// cut (`docs/stscript/commands/server-chat.md`).
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["messages", "message"],
        shape: Shape::WHOLE,
        named: &[
            Arg::text("names").of(Kind::Bool),
            Arg::text("hidden").of(Kind::Bool),
            Arg::text("role").among(&["system", "assistant", "user"]),
        ],
        act: Act::Later(read_out),
    },
    Command {
        names: &["message-role"],
        shape: Shape::WHOLE,
        named: &[Arg::text("at").of(Kind::Number)],
        act: Act::Later(role),
    },
    Command {
        names: &["message-name"],
        shape: Shape::WHOLE,
        named: &[Arg::text("at").of(Kind::Number)],
        act: Act::Later(sender),
    },
    Command {
        names: &["hide"],
        shape: Shape::WHOLE,
        named: &[Arg::text("name")],
        act: Act::Later(hide),
    },
    Command {
        names: &["unhide"],
        shape: Shape::WHOLE,
        named: &[Arg::text("name")],
        act: Act::Later(unhide),
    },
    Command {
        names: &["cut"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Later(cut),
    },
    Command {
        names: &["delname", "cancel"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Later(delete_by_name),
    },
];

/// `/messages 5-10`: the text of one message or of a range, as
/// `getMessagesCallback` joins them: a blank line apart, with the sender's
/// name unless `names=off`, leaving out the hidden ones unless `hidden=on`.
fn read_out<'f, 'c, 'r>(call: &'f mut Call<'c, 'r>) -> Answer<'f> {
    Box::pin(async move {
        let held = read(call.run)?;
        let asked = call.text();
        let Some((start, end)) = range(&asked, held.len()) else {
            return Ok(warned(call, &format!("invalid range: {asked}")).await);
        };
        let names = !call.named.is_off("names");
        let hidden = call.named.is_on("hidden");
        let role = call.named.text("role");
        if let Some(role) = &role
            && !["system", "assistant", "user"].contains(&role.as_str())
        {
            return Err(Error::refused(format!(
                "invalid role provided. Expected one of: system, assistant, user. Got: {role}"
            )));
        }
        let mut found: Vec<String> = Vec::new();
        for index in start..=end {
            let Some(message) = held.message(index) else {
                continue;
            };
            if role
                .as_deref()
                .is_some_and(|role| role != role_of(&held, index))
            {
                continue;
            }
            if !hidden && message.hidden() {
                continue;
            }
            found.push(if names {
                format!("{}: {}", message.speaker().name(), message.text())
            } else {
                message.text().to_owned()
            });
        }
        Ok(Value::Text(found.join("\n\n")))
    })
}

/// `/message-role at=-2 assistant`: reads the role a message carries, or sets
/// it. `system` is the narrator's, which lives in `extra.type`.
fn role<'f, 'c, 'r>(call: &'f mut Call<'c, 'r>) -> Answer<'f> {
    Box::pin(async move {
        let held = read(call.run)?;
        let at = call.named.text("at");
        let Some(index) = message_at(at.as_deref(), held.len()) else {
            return Ok(warned(call, "no message found at the specified index").await);
        };
        let asked = call.text().trim().to_lowercase();
        if !["user", "assistant", "system"].contains(&asked.as_str()) {
            return Ok(Value::Text(role_of(&held, index).to_owned()));
        }
        let wanted = asked.clone();
        change(call.run, move |held| {
            let mut extra = held
                .message(index)
                .and_then(|message| message.extra().cloned())
                .unwrap_or_default();
            if wanted == "system" {
                extra.insert("type".to_owned(), Json::String(NARRATOR_TYPE.to_owned()));
            } else {
                extra.shift_remove("type");
            }
            if !held.set_field(index, "extra", Some(Json::Object(extra))) {
                return Err(ChatError::NoMessage(index));
            }
            let _user = held.set_field(index, "is_user", Some(Json::Bool(wanted == "user")));
            Ok(())
        })?;
        Ok(Value::Text(asked))
    })
}

/// `/message-name at=-2 Chloe`: reads the name a message was sent under, or
/// sets it, with the picture that name carries.
fn sender<'f, 'c, 'r>(call: &'f mut Call<'c, 'r>) -> Answer<'f> {
    Box::pin(async move {
        let held = read(call.run)?;
        let at = call.named.text("at");
        let Some(index) = message_at(at.as_deref(), held.len()) else {
            return Ok(warned(call, "no message found at the specified index").await);
        };
        let wanted = call.text().trim().to_owned();
        if wanted.is_empty() {
            let name = held
                .message(index)
                .map(|message| (*message.speaker().name()).to_owned())
                .unwrap_or_default();
            return Ok(Value::Text(name));
        }
        let by_user = held
            .message(index)
            .is_some_and(|message| message.speaker().is_user());
        let shown = if by_user {
            as_persona(call.run, &wanted)
        } else {
            as_character(call.run, &wanted, None)
        };
        let named = shown.name.clone();
        change(call.run, move |held| {
            if !held.set_field(index, "name", Some(Json::String(shown.name.clone()))) {
                return Err(ChatError::NoMessage(index));
            }
            let _forced = held.set_field(
                index,
                "force_avatar",
                shown.force_avatar.clone().map(Json::String),
            );
            let _held = held.set_field(
                index,
                "original_avatar",
                shown.original_avatar.clone().map(Json::String),
            );
            Ok(())
        })?;
        Ok(Value::Text(named))
    })
}

/// `/hide 3-5`: keeps the messages of a range out of the prompt, with no
/// argument the last one alone, and with `name=` only the ones that name sent.
fn hide<'f, 'c, 'r>(call: &'f mut Call<'c, 'r>) -> Answer<'f> {
    Box::pin(async move { shown(call, true).await })
}

/// `/unhide 3-5`: puts them back in.
fn unhide<'f, 'c, 'r>(call: &'f mut Call<'c, 'r>) -> Answer<'f> {
    Box::pin(async move { shown(call, false).await })
}

/// `hideChatMessageRange` in `public/scripts/chats.js`, which both commands
/// call: every message of the range the name filter lets through, and nothing
/// where the range is no range.
async fn shown(call: &mut Call<'_, '_>, hidden: bool) -> Result<Value, Error> {
    let held = read(call.run)?;
    let asked = (call.has_unnamed)
        .then(|| call.text())
        .filter(|text| !text.is_empty());
    let Some((start, end)) = range_or_last(asked.as_deref(), held.len()) else {
        let said = asked.unwrap_or_default();
        return Ok(warned(call, &format!("invalid range: {said}")).await);
    };
    let only = call
        .named
        .text("name")
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty());
    change(call.run, |held| {
        for index in start..=end {
            let sent_by = held
                .message(index)
                .map(|message| (*message.speaker().name()).to_owned());
            let Some(sent_by) = sent_by else {
                continue;
            };
            if only.as_deref().is_some_and(|only| only != sent_by) {
                continue;
            }
            let _set = held.set_hidden(index, hidden);
        }
        Ok(())
    })?;
    Ok(Value::default())
}

/// `/cut 0-10`: deletes a message or a range of them, and answers their text,
/// one per line with a newline after the last, as `doMesCut` builds it
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/power-user.js#L2832>).
fn cut<'f, 'c, 'r>(call: &'f mut Call<'c, 'r>) -> Answer<'f> {
    Box::pin(async move {
        let held = read(call.run)?;
        let asked = call.text();
        let Some((start, end)) = range(&asked, held.len()) else {
            return Ok(warned(call, "must provide a Message ID or a range to cut").await);
        };
        let text = change(call.run, |held| {
            let mut text = String::new();
            for index in (start..=end.min(held.len().saturating_sub(1))).rev() {
                let gone = held.message(index).map(|message| message.text().to_owned());
                if let Some(gone) = gone {
                    text.insert_str(0, &format!("{gone}\n"));
                    let _deleted = held.delete(index);
                }
            }
            Ok(text)
        })?;
        Ok(Value::Text(text))
    })
}

/// `/delname Chloe`: deletes every message that name sent.
fn delete_by_name<'f, 'c, 'r>(call: &'f mut Call<'c, 'r>) -> Answer<'f> {
    Box::pin(async move {
        let name = call.text().trim().to_owned();
        if name.is_empty() {
            return Ok(warned(call, "no name provided for /delname").await);
        }
        change(call.run, |held| {
            let sent: Vec<usize> = (0..held.len())
                .filter(|&index| {
                    held.message(index)
                        .is_some_and(|message| *message.speaker().name() == name)
                })
                .collect();
            for index in sent.into_iter().rev() {
                let _deleted = held.delete(index);
            }
            Ok(())
        })?;
        Ok(Value::default())
    })
}

/// The role a message carries, as `/messages role=` and `/message-role` read
/// it: the narrator's is `system`, the user's is `user`, and every other one
/// is `assistant`.
fn role_of(held: &Chat, index: usize) -> &'static str {
    let Some(message) = held.message(index) else {
        return "assistant";
    };
    let narrator = message
        .extra()
        .and_then(|extra| extra.get("type"))
        .and_then(Json::as_str)
        == Some(NARRATOR_TYPE);
    match (narrator, message.speaker().is_user()) {
        (true, false) => "system",
        (false, true) => "user",
        _ => "assistant",
    }
}
