//! The quick reply sets, `QuickReplies/<set>.json`, and their replies, read
//! and proposed.

use serde_json::{Map, Value, json};

use super::super::change::{Applied, Field, Target};
use super::super::fields::{self, Spec, flag, text};
use super::super::tools::{Ran, Refusal, tool};
use crate::api::error::{Code, Error};
use crate::api::state::Shared;
use crate::format::quick_reply::{QuickReply, Set};
use crate::provider::backend::Tool;
use crate::store::data_dir::{Kind as Folder, safe_name};
use crate::store::presets::folder::{Folder as Sets, PresetError};
use crate::store::settings::quick_replies as qr_settings;

/// The fields of a reply, by the names SillyTavern's set files give them.
const SPEC: Spec = &[
    text("label").description("Button label shown to the user."),
    text("title").description("Tooltip text for the button."),
    text("message").description("Text or /STscript command executed when pressed."),
    flag("showLabel").description("Show label beside icon."),
    flag("isHidden").description("Hide button from the bar (auto-execute / script only)."),
    flag("executeOnStartup").description("Auto-execute on app startup."),
    flag("executeOnUser").description("Auto-execute after a user message."),
    flag("executeOnAi").description("Auto-execute after an AI reply."),
    flag("executeOnChatChange").description("Auto-execute when switching chats."),
    flag("executeOnNewChat").description("Auto-execute on a new chat."),
    flag("executeBeforeGeneration").description("Auto-execute before generating a reply."),
];

pub(in super::super) fn tools() -> Vec<Tool> {
    vec![
        tool(
            "list_quick_replies",
            "Lists every quick reply set with its replies and which sets are enabled globally. message is what the button sends, an STscript when it starts with a slash.",
            json!({"type": "object", "properties": {}}),
        ),
        tool(
            "propose_quick_reply",
            "Proposes a new quick reply, or changes to one. A new reply needs a `label`. A set that does not exist yet is made with the reply. Nothing is saved until the user applies it.",
            json!({
                "type": "object",
                "properties": {
                    "set": {"type": "string"},
                    "id": {"type": "integer", "description": "The reply to change. Leave it out for a new reply."},
                    "summary": {"type": "string", "description": "One sentence on what the proposal does."},
                    "fields": fields::properties(SPEC),
                },
                "required": ["set", "summary", "fields"],
            }),
        ),
    ]
}

pub(in super::super) fn run(
    shared: &Shared,
    name: &str,
    arguments: &Value,
) -> Option<Result<Ran, Refusal>> {
    let ran = match name {
        "list_quick_replies" => list(shared),
        "propose_quick_reply" => propose(shared, arguments),
        _ => return None,
    };
    Some(ran)
}

fn sets(shared: &Shared) -> Sets<'_> {
    Sets::new(shared.data(), Folder::QuickReplies)
}

fn migrated(raw: &Map<String, Value>) -> Map<String, Value> {
    Set::from_fields(raw).to_fields()
}

fn replies(set: &Map<String, Value>) -> Vec<Map<String, Value>> {
    set.get("qrList")
        .and_then(Value::as_array)
        .map(|replies| {
            replies
                .iter()
                .filter_map(Value::as_object)
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

fn id_of(reply: &Map<String, Value>) -> Option<i64> {
    reply.get("id").and_then(Value::as_i64)
}

fn list(shared: &Shared) -> Result<Ran, Refusal> {
    let store = sets(shared);
    let global: Vec<String> = shared
        .settings()
        .map(|settings| {
            qr_settings::config(&settings)
                .set_list
                .into_iter()
                .map(|link| link.set)
                .collect()
        })
        .unwrap_or_default();
    let mut found = Vec::new();
    for name in store.names().map_err(Error::from)? {
        let Ok(raw) = store.read(&name) else { continue };
        let set = migrated(&raw);
        let shown: Vec<Value> = replies(&set)
            .iter()
            .map(|reply| {
                let mut shown = fields::view(SPEC, reply);
                shown.insert("id".to_owned(), json!(id_of(reply)));
                Value::Object(shown)
            })
            .collect();
        let is_global = global.iter().any(|enabled| enabled == &name);
        found.push(json!({"set": name, "global": is_global, "replies": shown}));
    }
    let shown = format!("Listed {} quick reply sets", found.len());
    Ok(Ran::read(json!({"sets": found, "global": global}), shown))
}

fn propose(shared: &Shared, arguments: &Value) -> Result<Ran, Refusal> {
    let (summary, given) = super::proposal_of(arguments)?;
    let set = super::text(arguments, "set")?;
    let id = arguments.get("id").and_then(Value::as_i64);
    let held = match id {
        Some(id) => {
            let file = migrated(&sets(shared).read(&set).map_err(Error::from)?);
            Some(
                replies(&file)
                    .into_iter()
                    .find(|reply| id_of(reply) == Some(id))
                    .ok_or_else(|| Refusal(format!("{set} has no reply {id}")))?,
            )
        }
        None => None,
    };
    let label_blank = given
        .get("label")
        .and_then(Value::as_str)
        .is_some_and(|label| label.trim().is_empty());
    if held.is_none() && (!given.contains_key("label") || label_blank) {
        return Err(Refusal::from("a new quick reply needs a non-empty `label`"));
    }
    let fields = fields::proposed(SPEC, held.as_ref(), given)?;
    let label = held
        .as_ref()
        .or(Some(given))
        .and_then(|reply| reply.get("label"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    let title = if label.is_empty() {
        set.clone()
    } else {
        format!("{set}: {label}")
    };
    let is_new_set = id.is_none() && sets(shared).read(&set).is_err();
    let hint = is_new_set.then(|| {
        format!("Quick reply set {set:?} is new; enable it in Settings -> Quick Replies to show its buttons in chats.")
    });
    Ok(Ran::proposed_with_note(
        Target::QuickReply { set, id },
        title,
        summary,
        fields,
        hint,
    ))
}

fn load_or_new_set(
    store: &Sets<'_>,
    set: &str,
    creating: bool,
) -> Result<Map<String, Value>, Error> {
    match store.read(set) {
        Ok(raw) => Ok(migrated(&raw)),
        Err(PresetError::Missing(_)) if creating => Ok(Set::new(set).to_fields()),
        Err(failed) => Err(failed.into()),
    }
}

pub(in super::super) fn apply(
    shared: &Shared,
    set: &str,
    id: Option<i64>,
    fields: &[Field],
) -> Result<Applied, Error> {
    let store = sets(shared);
    let mut file = load_or_new_set(&store, set, id.is_none())?;
    let mut all = replies(&file);
    let at = match id {
        Some(id) => Some(
            all.iter()
                .position(|reply| id_of(reply) == Some(id))
                .ok_or_else(|| Error::new(Code::NotFound, format!("{set} has no reply {id}")))?,
        ),
        None => None,
    };
    let afters = fields::chosen(SPEC, at.map(|at| &all[at]), fields)?;
    super::require_text(
        &afters,
        "label",
        at.is_none(),
        "a new quick reply needs a `label`",
    )?;
    match at {
        Some(at) => all[at].extend(afters),
        None => {
            let index = file.get("idIndex").and_then(Value::as_i64).unwrap_or(0);
            let next = all
                .iter()
                .filter_map(id_of)
                .map(|id| id + 1)
                .max()
                .unwrap_or(0);
            let id = index.max(next).max(1);
            let mut reply = QuickReply::new(id, "", "").to_fields();
            reply.extend(afters);
            all.push(reply);
            file.insert("idIndex".to_owned(), json!(id + 1));
        }
    }
    file.insert(
        "qrList".to_owned(),
        Value::Array(all.into_iter().map(Value::Object).collect()),
    );
    store.save(set, &file)?;
    let target = safe_name(set).unwrap_or_else(|| set.to_owned());
    Ok(Applied { target })
}
