//! The commands over the quick replies of one set.

use serde_json::Value as Json;

use super::{ID, LABEL, SET, flag, missing, named_set, place, unnamed_set, written};
use crate::extensions::script::commands::{Act, Arg, Call, Command};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::Value;
use crate::format::quick_reply::{QuickReply, Set};

/// The five commands that read and write the quick replies of a set.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["qr-list"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(list),
    },
    Command {
        names: &["qr-get"],
        shape: Shape::NONE,
        named: &[SET, LABEL, ID],
        act: Act::Now(get),
    },
    Command {
        names: &["qr-create"],
        shape: Shape::WHOLE,
        named: WRITTEN,
        act: Act::Now(create),
    },
    Command {
        names: &["qr-update"],
        shape: Shape::WHOLE,
        named: CHANGED,
        act: Act::Now(update),
    },
    Command {
        names: &["qr-delete"],
        shape: Shape::WHOLE,
        named: &[SET, LABEL, ID],
        act: Act::Now(delete),
    },
];

/// What `/qr-create` writes: the set it goes in, the button, and the trigger
/// of every automatic run.
const WRITTEN: &[Arg] = &[
    SET,
    LABEL,
    Arg::text("icon"),
    Arg::text("title"),
    Arg::text("automationId"),
    Arg::text("automationid"),
    super::switch("showlabel"),
    super::switch("hidden"),
    super::switch("startup"),
    super::switch("user"),
    super::switch("bot"),
    super::switch("load"),
    super::switch("new"),
    super::switch("group"),
    super::switch("generation"),
];

/// What `/qr-update` changes: the same, the quick reply it names, and the
/// label it gives it instead.
const CHANGED: &[Arg] = &[
    SET,
    LABEL,
    ID,
    Arg::text("newlabel"),
    Arg::text("icon"),
    Arg::text("title"),
    Arg::text("automationId"),
    Arg::text("automationid"),
    super::switch("showlabel"),
    super::switch("hidden"),
    super::switch("startup"),
    super::switch("user"),
    super::switch("bot"),
    super::switch("load"),
    super::switch("new"),
    super::switch("group"),
    super::switch("generation"),
];

/// `/qr-list MySet`: the labels of the set's quick replies, as a JSON list in
/// the order the file holds them.
fn list(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let Some(set) = unnamed_set(call)? else {
        return Ok(missing());
    };
    let labels: Vec<Json> = set
        .replies
        .iter()
        .map(|reply| Json::String(reply.label.clone()))
        .collect();
    Ok(Value::Text(Json::Array(labels).to_string()))
}

/// `/qr-get set=MySet label=Greet`: every property of the quick reply, as the
/// keys of a JSON object, which are the keys its file carries.
fn get(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    if !call.named.has("id") && !call.named.has("label") {
        return Err(Error::refused("/qr-get needs id= or label="));
    }
    let Some(set) = named_set(call)? else {
        return Ok(missing());
    };
    let Some(at) = place(call, &set, None) else {
        return Ok(missing());
    };
    Ok(Value::Text(
        Json::Object(set.replies[at].to_fields()).to_string(),
    ))
}

/// `/qr-create set=MySet label=Greet /echo hi`: adds a quick reply to the
/// set, running what the unnamed argument holds.
fn create(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let message = call.text();
    let Some(mut set) = named_set(call)? else {
        return Ok(missing());
    };
    let id = next_id(&set);
    set.id_index = id;
    let mut reply = QuickReply::new(id, call.named.text("label").unwrap_or_default(), message);
    fill(call, &mut reply);
    set.replies.push(reply);
    written(call, &set)
}

/// `/qr-update set=MySet label=Greet newlabel=Hello /echo hi`: changes the
/// quick reply, leaving every field the call says nothing about.
fn update(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let message = call.text();
    let Some(mut set) = named_set(call)? else {
        return Ok(missing());
    };
    let Some(at) = place(call, &set, None) else {
        return Ok(missing());
    };
    let reply = &mut set.replies[at];
    if !message.trim().is_empty() {
        reply.message = message;
    }
    if let Some(label) = call.named.text("newlabel") {
        reply.label = label;
    }
    fill(call, reply);
    written(call, &set)
}

/// `/qr-delete set=MySet Greet`: takes the quick reply out of the set.
fn delete(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let label = call.text();
    let Some(mut set) = named_set(call)? else {
        return Ok(missing());
    };
    let Some(at) = place(call, &set, Some(label.trim())) else {
        return Ok(missing());
    };
    set.replies.remove(at);
    written(call, &set)
}

/// The fields `/qr-create` and `/qr-update` set, each left alone where the
/// call says nothing about it: the button's look, and the trigger of every
/// automatic run but the world info one, which `automationId` names.
fn fill(call: &Call<'_, '_>, reply: &mut QuickReply) {
    if let Some(icon) = call.named.text("icon") {
        reply.icon = Some(icon);
    }
    if let Some(title) = call.named.text("title") {
        reply.title = title;
    }
    if let Some(id) = call.named.any(&["automationId", "automationid"]) {
        reply.automation_id = id.text();
    }
    for (name, field) in [
        ("showlabel", &mut reply.show_label),
        ("hidden", &mut reply.is_hidden),
        ("startup", &mut reply.execute_on_startup),
        ("user", &mut reply.execute_on_user),
        ("bot", &mut reply.execute_on_ai),
        ("load", &mut reply.execute_on_chat_change),
        ("group", &mut reply.execute_on_group_member_draft),
        ("new", &mut reply.execute_on_new_chat),
        ("generation", &mut reply.execute_before_generation),
    ] {
        if let Some(given) = flag(call, name) {
            *field = given;
        }
    }
}

/// The number a new quick reply is given, and the number the set counts on
/// from: two past the highest number the set has handed out or its replies
/// carry, since SillyTavern counts one past that and then writes the number
/// after it to the reply and to the set alike
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/quick-reply/src/QuickReplySet.js#L210>).
fn next_id(set: &Set) -> i64 {
    let held = set
        .replies
        .iter()
        .filter_map(|reply| reply.id)
        .max()
        .unwrap_or_default();
    held.max(set.id_index).saturating_add(2)
}
