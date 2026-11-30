use serde_json::Value as Json;

use super::{change, digits, read, refused, warned};
use crate::api::routes::chats::now;
use crate::extensions::script::commands::{Act, Answer, Call, Command};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::Value;
use crate::format::chat::Chat;
use crate::store::chats::{At, ChatError, Fork};

/// `chat_metadata.pick_reroll_seed`, which `{{pick}}` draws on.
const REROLL_KEY: &str = "pick_reroll_seed";

/// The chat file itself: its name, the copies a branch and a checkpoint make
/// of it, and the two keys of its metadata a script sets directly.
///
/// `/delchat`, `/newchat` and `/random` are not here: each one leaves the run
/// without the chat it belongs to, so they need the client to follow along and
/// go with the commands that change which chat is open.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["getchatname"],
        shape: Shape::NONE,
        named: &[],
        act: Act::Now(name),
    },
    Command {
        names: &["renamechat"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Later(rename),
    },
    Command {
        names: &["forcesave"],
        shape: Shape::NONE,
        named: &[],
        act: Act::Now(force_save),
    },
    Command {
        names: &["reroll-pick"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(reroll),
    },
    Command {
        names: &["branch-create"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Later(branch),
    },
    Command {
        names: &["checkpoint-create"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Later(checkpoint),
    },
    Command {
        names: &["checkpoint-get"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Later(checkpoint_of),
    },
    Command {
        names: &["checkpoint-list"],
        shape: Shape::NONE,
        named: &[],
        act: Act::Now(checkpoints),
    },
    Command {
        names: &["checkpoint-parent"],
        shape: Shape::NONE,
        named: &[],
        act: Act::Now(parent),
    },
];

/// `/getchatname`: the chat's file name, without `.jsonl`.
fn name(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    Ok(Value::Text(call.run.site().chat.clone()))
}

/// `/renamechat Tea with Ada`: renames the chat's file, and the run goes on
/// against the new name.
fn rename<'f, 'c, 'r>(call: &'f mut Call<'c, 'r>) -> Answer<'f> {
    Box::pin(async move {
        let wanted = call.text();
        if wanted.is_empty() {
            return Ok(warned(
                call,
                "name must be provided as an argument to rename this chat",
            )
            .await);
        }
        let named = {
            let folder = super::folder(call.run);
            let chat = &call.run.site().chat;
            call.run
                .state()
                .chats()
                .rename(folder, chat, &wanted)
                .map_err(refused)?
        };
        call.run.renamed(named);
        Ok(Value::default())
    })
}

/// `/forcesave`: writes the chat and the settings out. Every change a script
/// makes is already on disk when its step ends, so this reads the chat and
/// writes it back unchanged, which is what refreshes its integrity and its
/// backup.
fn force_save(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    change(call.run, |_held| Ok::<(), ChatError>(()))?;
    Ok(Value::default())
}

/// `/reroll-pick 7`: the seed every `{{pick}}` of this chat draws on. Without
/// a number the seed goes up by one. Answers the seed it set.
fn reroll(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let asked = call.text();
    let given = digits(&asked);
    let held = read(call.run)?;
    let current = seed_of(&held);
    let wanted = given.unwrap_or_else(|| current.saturating_add(1));
    change(call.run, |held| {
        if !held.set_metadata(REROLL_KEY, Some(Json::from(wanted))) {
            return Err(ChatError::NoHeader(REROLL_KEY.to_owned()));
        }
        Ok(())
    })?;
    Ok(Value::Text(wanted.to_string()))
}

/// `/branch-create 12`: a copy of the chat up to that message, which
/// SillyTavern then opens. Answers the new chat's name.
fn branch<'f, 'c, 'r>(call: &'f mut Call<'c, 'r>) -> Answer<'f> {
    Box::pin(async move {
        let at = call.named.text("mesId").or_else(|| asked_index(call));
        let Some(index) = plain_index(at.as_deref(), read(call.run)?.len()) else {
            return Ok(warned(call, "invalid message ID was provided").await);
        };
        forked(call, index, Fork::Branch { swipe: None }).await
    })
}

/// `/checkpoint-create Before the duel`: a named copy of the chat up to a
/// message, which SillyTavern stays in the current chat for. Answers the new
/// chat's name.
fn checkpoint<'f, 'c, 'r>(call: &'f mut Call<'c, 'r>) -> Answer<'f> {
    Box::pin(async move {
        let at = call.named.text("mesId");
        let Some(index) = plain_index(at.as_deref(), read(call.run)?.len()) else {
            return Ok(warned(call, "invalid message ID was provided").await);
        };
        let wanted = call.text();
        let named = (!wanted.is_empty()).then_some(wanted.as_str());
        forked(call, index, Fork::Checkpoint { name: named }).await
    })
}

/// Makes the copy and answers its name, through the store, so the change feed
/// sees both the copy and the link this chat now carries to it.
async fn forked(call: &mut Call<'_, '_>, index: usize, fork: Fork<'_>) -> Result<Value, Error> {
    let chats = call.run.state().chats();
    let folder = super::folder(call.run);
    let chat = &call.run.site().chat;
    let seen = chats.open(folder, chat).map_err(refused)?.revision;
    let made = chats
        .fork(
            folder,
            At {
                chat,
                seen: &seen,
                message: index,
            },
            fork,
            now(),
        )
        .map_err(refused)?;
    Ok(Value::Text(made.name))
}

/// `/checkpoint-get 12`: the name of the chat a message's checkpoint made, or
/// the empty string when it has none.
fn checkpoint_of<'f, 'c, 'r>(call: &'f mut Call<'c, 'r>) -> Answer<'f> {
    Box::pin(async move {
        let held = read(call.run)?;
        let at = call.named.text("mesId").or_else(|| asked_index(call));
        let Some(index) = plain_index(at.as_deref(), held.len()) else {
            return Ok(warned(call, "invalid message ID was provided").await);
        };
        Ok(Value::Text(link_of(&held, index).unwrap_or_default()))
    })
}

/// `/checkpoint-list`: the messages of this chat that carry a checkpoint, as a
/// JSON list of their indices, or of the chat names `links=true` asks for.
fn checkpoints(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let links = call.named.is_on("links");
    let held = read(call.run)?;
    let found: Vec<Json> = (0..held.len())
        .filter_map(|index| {
            let name = link_of(&held, index)?;
            Some(if links {
                Json::String(name)
            } else {
                Json::from(index)
            })
        })
        .collect();
    Ok(Value::Text(Json::Array(found).to_string()))
}

/// `/checkpoint-parent`: the chat this one was forked from, which is
/// `chat_metadata.main_chat`, or the empty string for a chat that was not.
fn parent(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let held = read(call.run)?;
    let found = held
        .header()
        .and_then(|header| header.metadata()?.get("main_chat")?.as_str())
        .unwrap_or_default()
        .to_owned();
    Ok(Value::Text(found))
}

/// The message a `mesId=` or an unnamed argument names, which these commands
/// take as it stands rather than as a depth, with the last message where
/// nothing names one, as `getLastMessageId` gives it
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/bookmarks.js#L482>).
fn plain_index(at: Option<&str>, len: usize) -> Option<usize> {
    let Some(at) = at else {
        return len.checked_sub(1);
    };
    let found = crate::extensions::script::run::value::number(at)?;
    if found.trunc() != found || found < 0.0 {
        return None;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the value is whole, not negative, and checked against the chat's length"
    )]
    let whole = found as u64;
    usize::try_from(whole).ok().filter(|&index| index < len)
}

/// The unnamed argument as a message index, where the command takes one that
/// way as well as through `mesId=`.
fn asked_index(call: &Call<'_, '_>) -> Option<String> {
    let asked = call.text();
    (!asked.is_empty()).then_some(asked)
}

/// The chat `extra.bookmark_link` of one message names.
fn link_of(held: &Chat, index: usize) -> Option<String> {
    let found = held
        .message(index)?
        .extra()?
        .get("bookmark_link")?
        .as_str()?;
    (!found.is_empty()).then(|| found.to_owned())
}

/// The seed `{{pick}}` draws on now, which is zero for a chat that names none.
fn seed_of(held: &Chat) -> i64 {
    held.header()
        .and_then(|header| header.metadata()?.get(REROLL_KEY)?.as_i64())
        .unwrap_or_default()
}
