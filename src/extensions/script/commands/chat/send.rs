use serde_json::{Map, Value as Json, json};

use super::{
    NARRATOR_TYPE, RETURN, as_character, card_named, change, place, read, returned, warned,
};
use crate::api::routes::chats::now;
use crate::extensions::script::commands::{Act, Answer, Arg, Call, Command, Kind};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::Value;
use crate::format::chat::Chat;
use crate::store::chats::ChatError;
use crate::store::settings::secrets;

/// `system_avatar` of SillyTavern's `public/script.js`, which a narrator
/// message shows.
const NARRATOR_AVATAR: &str = "img/five.png";

/// `comment_avatar` of the same file.
const COMMENT_AVATAR: &str = "img/quill.png";

/// `NARRATOR_NAME_KEY` and `NARRATOR_NAME_DEFAULT` of
/// `public/scripts/slash-commands.js`: the chat's own name for the narrator,
/// and the name it falls back to.
const NARRATOR_KEY: &str = "narrator_name";
const NARRATOR_NAME: &str = "System";

/// `COMMENT_NAME_DEFAULT` of the same file.
const COMMENT_NAME: &str = "Note";

/// `system_message_types.COMMENT` of `public/scripts/system-messages.js`,
/// which a comment carries in `extra.type`.
const COMMENT_TYPE: &str = "comment";

/// The four commands that add a message to the chat, and the name this chat
/// gives the narrator.
///
/// Each of the four writes its own key set in its own order, because
/// SillyTavern writes four different ones: `/send` carries only the compact
/// flag in `extra`, `/sendas` adds the one swipe a reply would have, and
/// `/comment` leaves out the `bias` the other two carry. That knowledge is
/// what this module hides.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["send"],
        shape: RAW,
        named: &[NAME, COMPACT, AT, RETURN],
        act: Act::Later(send),
    },
    Command {
        names: &["sendas"],
        shape: RAW,
        named: &[NAME_NEEDED, AVATAR, COMPACT, AT, RETURN],
        act: Act::Later(send_as),
    },
    Command {
        names: &["sys", "nar"],
        shape: RAW,
        named: &[NAME, COMPACT, AT, RETURN],
        act: Act::Later(narrate),
    },
    Command {
        names: &["comment"],
        shape: RAW,
        named: &[COMPACT, AT, RETURN],
        act: Act::Later(comment),
    },
    Command {
        names: &["sysname"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(narrator_name),
    },
];

const NAME: Arg = Arg::text("name");
const NAME_NEEDED: Arg = NAME.needed();
const AVATAR: Arg = Arg::text("avatar");
const COMPACT: Arg = Arg::text("compact").of(Kind::Bool);
const AT: Arg = Arg::text("at").of(Kind::Number);

/// The shape of the four commands that take the text of a message:
/// `rawQuotes`, so that a quoted message keeps its quotes.
const RAW: Shape = Shape {
    raw_quotes: true,
    ..Shape::WHOLE
};

/// `/send Hello`: a message from the user, with no reply generated. `name=`
/// sends it under another name, as a persona would. Its `extra` carries only
/// the compact flag, which is all `sendMessageAsUser` writes there
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/script.js#L5874>).
fn send<'f, 'c, 'r>(call: &'f mut Call<'c, 'r>) -> Answer<'f> {
    Box::pin(async move {
        let name = call
            .named
            .text("name")
            .unwrap_or_else(|| call.run.context().user.clone());
        let mut fields = Map::new();
        fields.insert("name".to_owned(), Json::String(name));
        fields.insert("is_user".to_owned(), Json::Bool(true));
        fields.insert("is_system".to_owned(), Json::Bool(false));
        dated(call, &mut fields);
        let mut extra = Map::new();
        extra.insert("isSmallSys".to_owned(), compact(call));
        fields.insert("extra".to_owned(), Json::Object(extra));
        added(call, fields).await
    })
}

/// `/sendas name="Chloe" Hello`: a message from a named character, which in a
/// group chat is how a script makes one member speak. SillyTavern gives it one
/// swipe holding its own text, so the client can swipe it like a reply
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/slash-commands.js#L5976>).
fn send_as<'f, 'c, 'r>(call: &'f mut Call<'c, 'r>) -> Answer<'f> {
    Box::pin(async move {
        let name = call
            .named
            .text("name")
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| call.run.context().char.clone());
        let avatar = call.named.text("avatar");
        if let Some(asked) = &avatar
            && card_named(call.run, asked).is_none()
        {
            return Ok(warned(call, &format!("character for avatar {asked} not found")).await);
        }
        let shown = as_character(call.run, &name, avatar.as_deref());
        let mut fields = Map::new();
        fields.insert("name".to_owned(), Json::String(shown.name));
        fields.insert("is_user".to_owned(), Json::Bool(false));
        fields.insert("is_system".to_owned(), Json::Bool(false));
        dated(call, &mut fields);
        if let Some(force) = shown.force_avatar {
            fields.insert("force_avatar".to_owned(), Json::String(force));
        }
        if let Some(original) = shown.original_avatar {
            fields.insert("original_avatar".to_owned(), Json::String(original));
        }
        fields.insert("extra".to_owned(), Json::Object(made_by(call, None)));
        let text = fields
            .get("mes")
            .and_then(Json::as_str)
            .unwrap_or_default()
            .to_owned();
        let carried = fields.get("extra").cloned().unwrap_or_default();
        fields.insert("swipe_id".to_owned(), Json::from(0));
        fields.insert("swipes".to_owned(), Json::Array(vec![Json::String(text)]));
        fields.insert(
            "swipe_info".to_owned(),
            Json::Array(vec![first_swipe(&fields, carried)]),
        );
        added(call, fields).await
    })
}

/// `/sys The sun sets`: a narrator message, under the name this chat gave the
/// narrator.
fn narrate<'f, 'c, 'r>(call: &'f mut Call<'c, 'r>) -> Answer<'f> {
    Box::pin(async move {
        let held = read(call.run)?;
        let name = call
            .named
            .text("name")
            .unwrap_or_else(|| narrator_of(&held).unwrap_or_else(|| NARRATOR_NAME.to_owned()));
        let mut fields = Map::new();
        fields.insert("name".to_owned(), Json::String(name));
        fields.insert("is_user".to_owned(), Json::Bool(false));
        fields.insert("is_system".to_owned(), Json::Bool(false));
        dated(call, &mut fields);
        fields.insert(
            "force_avatar".to_owned(),
            Json::String(NARRATOR_AVATAR.to_owned()),
        );
        fields.insert(
            "extra".to_owned(),
            Json::Object(made_by(call, Some(NARRATOR_TYPE))),
        );
        added(call, fields).await
    })
}

/// `/comment A note`: a message the prompt leaves out, which SillyTavern
/// writes hidden and under its own name. Its `extra` carries no `bias`, which
/// `sendCommentMessage` alone leaves out.
fn comment<'f, 'c, 'r>(call: &'f mut Call<'c, 'r>) -> Answer<'f> {
    Box::pin(async move {
        let mut fields = Map::new();
        fields.insert("name".to_owned(), Json::String(COMMENT_NAME.to_owned()));
        fields.insert("is_user".to_owned(), Json::Bool(false));
        fields.insert("is_system".to_owned(), Json::Bool(true));
        dated(call, &mut fields);
        fields.insert(
            "force_avatar".to_owned(),
            Json::String(COMMENT_AVATAR.to_owned()),
        );
        let mut extra = made_by(call, Some(COMMENT_TYPE));
        extra.shift_remove("bias");
        fields.insert("extra".to_owned(), Json::Object(extra));
        added(call, fields).await
    })
}

/// `send_date` and `mes`, which the four senders write in the same place: the
/// text trimmed, with the macros of its argument already resolved.
fn dated(call: &Call<'_, '_>, fields: &mut Map<String, Json>) {
    fields.insert("send_date".to_owned(), Json::String(now().to_iso()));
    fields.insert(
        "mes".to_owned(),
        Json::String(call.text().trim().to_owned()),
    );
}

/// The `extra` a message a command made carries: `kind` as its `type` when it
/// has one, a `bias` that is always null here, the moment it was made, the
/// compact flag, and the api and model SillyTavern names a manual message with.
fn made_by(call: &Call<'_, '_>, kind: Option<&str>) -> Map<String, Json> {
    let mut extra = Map::new();
    if let Some(kind) = kind {
        extra.insert("type".to_owned(), Json::String(kind.to_owned()));
    }
    extra.insert("bias".to_owned(), Json::Null);
    extra.insert("gen_id".to_owned(), Json::from(now().unix_millis()));
    extra.insert("isSmallSys".to_owned(), compact(call));
    extra.insert("api".to_owned(), Json::String("manual".to_owned()));
    extra.insert("model".to_owned(), Json::String("slash command".to_owned()));
    extra
}

/// Whether `compact=` asked for the client's compact layout.
fn compact(call: &Call<'_, '_>) -> Json {
    Json::Bool(call.named.is_on("compact"))
}

/// The `swipe_info` of the one swipe `/sendas` writes, which carries the
/// message's own date and `extra` and no generation times.
fn first_swipe(fields: &Map<String, Json>, extra: Json) -> Json {
    let mut info = Map::new();
    info.insert(
        "send_date".to_owned(),
        fields.get("send_date").cloned().unwrap_or_default(),
    );
    info.insert("gen_started".to_owned(), Json::Null);
    info.insert("gen_finished".to_owned(), Json::Null);
    info.insert("extra".to_owned(), extra);
    Json::Object(info)
}

/// Writes one message into the chat at the place `at=` names, or at the end,
/// and answers it the way `return=` asks
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/slash-commands.js#L5999>).
/// The chat is marked `tainted`, as every one of the four marks it, which is
/// what keeps a greeting's macros from being resolved again.
async fn added(call: &mut Call<'_, '_>, fields: Map<String, Json>) -> Result<Value, Error> {
    let text = fields
        .get("mes")
        .and_then(Json::as_str)
        .unwrap_or_default()
        .to_owned();
    let line = Json::Object(fields.clone());
    let at = call.named.text("at");
    let _index = change(call.run, |held| {
        if held.header().is_none() {
            let lines = std::iter::once(fresh_header()).chain(held.lines().iter().cloned());
            *held = Chat::from_lines(lines.collect());
        }
        let where_to = place(at.as_deref(), held.len());
        let _tainted = held.set_metadata("tainted", Some(Json::Bool(true)));
        Ok(held.insert(where_to, fields.clone()))
    })?;
    returned(call, "none", text, &line).await
}

/// The header `saveChat` writes, for a file that holds none: without it the
/// first message would be read as the header.
fn fresh_header() -> Json {
    json!({
        "chat_metadata": {"integrity": secrets::id()},
        "user_name": "unused",
        "character_name": "unused",
    })
}

/// `/sysname Storyteller`: the name future narrator messages carry in this
/// chat, which lives in `chat_metadata.narrator_name`. An empty argument puts
/// the default back.
fn narrator_name(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let asked = call.text();
    let name = if asked.is_empty() {
        NARRATOR_NAME.to_owned()
    } else {
        asked
    };
    let chat = call.run.site().chat.clone();
    change(call.run, |held| {
        if !held.set_metadata(NARRATOR_KEY, Some(Json::String(name.clone()))) {
            return Err(ChatError::NoHeader(chat.clone()));
        }
        Ok(())
    })?;
    Ok(Value::default())
}

/// The name this chat gave the narrator, when it gave one.
fn narrator_of(held: &Chat) -> Option<String> {
    let found = held.header()?.metadata()?.get(NARRATOR_KEY)?;
    Some(found.as_str()?.to_owned()).filter(|name| !name.is_empty())
}
