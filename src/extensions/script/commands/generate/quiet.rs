//! The generations that ask with the chat as context: `/gen` and `/ask`,
//! whose answer comes back down the pipe, and `/sysgen`, whose answer the
//! narrator says.

use serde_json::Value as Json;

use super::{LENGTH, STOP, TRIM, asking, length, refused, speaker, stops, taken};
use crate::api::routes::chats::now;
use crate::api::routes::chats::reply::{Kind, generate};
use crate::extensions::script::commands::{Act, Answer, Arg, Call, Command, Kind as ArgKind};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::Value;
use crate::format::chat::{Header, NewMessage};
use crate::prompt::build::text_completion::reply::trim_to_end_sentence;
use crate::store::chats::Folder;

/// `NARRATOR_NAME_DEFAULT` of SillyTavern's `public/scripts/slash-commands.js`.
const NARRATOR: &str = "System";

/// `NARRATOR_NAME_KEY` of the same file, which `/sysname` writes.
const NARRATOR_KEY: &str = "narrator_name";

/// The generations the chat is the context of.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["gen"],
        shape: Shape::WHOLE,
        named: &[
            Arg::text("name"),
            LENGTH,
            STOP,
            TRIM,
            Arg::text("lock").of(ArgKind::Bool),
        ],
        act: Act::Later(generated),
    },
    Command {
        names: &["ask"],
        shape: Shape::WHOLE,
        named: &[Arg::text("name").needed(), STOP],
        act: Act::Later(ask),
    },
    Command {
        names: &["sysgen"],
        shape: Shape::WHOLE,
        named: &[
            Arg::text("name"),
            LENGTH,
            STOP,
            TRIM,
            Arg::text("compact").of(ArgKind::Bool),
            Arg::text("return").among(&["none", "pipe"]),
        ],
        act: Act::Later(sysgen),
    },
];

/// `/gen prompt`: answers that prompt with the chat as context, and hands the
/// answer down the pipe. The chat keeps neither the prompt nor the answer.
fn generated<'f>(call: &'f mut Call<'_, '_>) -> Answer<'f> {
    Box::pin(async move {
        let asked = speaker(call);
        let text = quietly(call, asked).await?;
        Ok(Value::Text(trimmed(call, text)))
    })
}

/// `/ask name=X prompt`: puts the prompt in the chat as the user's message,
/// has X answer it there, and hands the answer down the pipe.
///
/// SillyTavern shows a toast and carries on when `name=` names no character.
/// A run on a server has nobody to show a toast to, so this refuses instead.
fn ask<'f>(call: &'f mut Call<'_, '_>) -> Answer<'f> {
    Box::pin(async move {
        let asked = speaker(call).ok_or_else(|| {
            Error::refused("name= has to name a character the characters folder holds")
        })?;
        let mut asking = asking(call, Kind::Send)?;
        asking.speaker = Some(asked);
        asking.send = Some(call.text());
        asking.stop = stops(call);
        let state = call.run.state().clone();
        let answered = call
            .run
            .sink()
            .pause(generate(&state, asking))
            .await
            .map_err(refused)?;
        Ok(Value::Text(taken(call, answered)?))
    })
}

/// `/sysgen prompt`: answers that prompt and puts the answer in the chat as
/// the narrator's message. `return=pipe` also hands it down the pipe, where
/// SillyTavern hands on nothing by default.
///
/// Its `name=` is the narrator's display name, so it does not pick the
/// character that answers, which `/gen name=` does.
fn sysgen<'f>(call: &'f mut Call<'_, '_>) -> Answer<'f> {
    Box::pin(async move {
        let said = quietly(call, None).await?;
        let said = trimmed(call, said);
        if said.trim().is_empty() {
            return Ok(Value::default());
        }
        let _index = narrate(call, &said)?;
        if call.named.text("return").as_deref() == Some("pipe") {
            return Ok(Value::Text(said));
        }
        Ok(Value::default())
    })
}

/// The answer to a quiet generation over the run's chat, which the chat keeps
/// no message of.
async fn quietly(call: &mut Call<'_, '_>, asked: Option<String>) -> Result<String, Error> {
    let mut asking = asking(call, Kind::Quiet)?;
    asking.instruction = call.text();
    asking.length = length(call);
    asking.stop = stops(call);
    asking.speaker = asked;
    let state = call.run.state().clone();
    let answered = call
        .run
        .sink()
        .pause(generate(&state, asking))
        .await
        .map_err(refused)?;
    taken(call, answered)
}

/// `trim=`: the answer cut back to its last whole sentence, which is
/// SillyTavern's `trimToSentence`, and off unless asked for.
fn trimmed(call: &Call<'_, '_>, text: String) -> String {
    if call.named.is_on("trim") {
        return trim_to_end_sentence(&text);
    }
    text
}

/// Puts `said` in the chat as the narrator's message, and answers its index.
///
/// SillyTavern's `/sysgen at=` inserts it among the messages instead, which
/// waits on the chat store taking an insert.
fn narrate(call: &Call<'_, '_>, said: &str) -> Result<usize, Error> {
    let site = call.run.site();
    let card = site
        .card
        .as_deref()
        .ok_or_else(|| Error::refused("the narrator needs a chat of one character's"))?;
    let folder = Folder::Card(card);
    let chats = call.run.state().chats();
    let opened = chats
        .open(folder, &site.chat)
        .map_err(|failed| Error::refused(failed.to_string()))?;
    let mut message = NewMessage::narrator(narrator(call, &opened.chat), said.to_owned(), now());
    message.extra.insert("api".to_owned(), "manual".into());
    message
        .extra
        .insert("model".to_owned(), "slash command".into());
    if call.named.is_on("compact") {
        message
            .extra
            .insert("isSmallSys".to_owned(), Json::Bool(true));
    }
    let (index, _revision) = chats
        .change(folder, &site.chat, &opened.revision, now(), |chat| {
            Ok(chat.append(message))
        })
        .map_err(|failed| Error::refused(failed.to_string()))?;
    Ok(index)
}

/// The name the narrator says it under: `name=`, else the one `/sysname` wrote
/// into this chat, else SillyTavern's own default.
fn narrator(call: &Call<'_, '_>, held: &crate::format::chat::Chat) -> String {
    call.named
        .text("name")
        .map(|given| given.trim().to_owned())
        .filter(|given| !given.is_empty())
        .or_else(|| {
            held.header()
                .and_then(Header::metadata)
                .and_then(|fields| fields.get(NARRATOR_KEY))
                .and_then(Json::as_str)
                .filter(|found| !found.is_empty())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| NARRATOR.to_owned())
}
