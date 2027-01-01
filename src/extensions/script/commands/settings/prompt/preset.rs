use serde_json::{Map, Value as Json};

use super::super::{Command, given, refused, settings};
use crate::extensions::script::commands::{Act, Arg, Call, Kind as ArgKind, is_off, is_on};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::Value;
use crate::store::data_dir::Kind;
use crate::store::presets::chat_completion::{ORDER_CHARACTER, Preset, PromptOrder};
use crate::store::presets::folder::Folder;

/// `custom_prompt_post_processing`, which the chat completion preset carries
/// and the request builder reads from it.
const PROCESSING: &str = "custom_prompt_post_processing";

/// The post-processing modes SillyTavern's server knows, `postProcessPrompt`
/// of `src/prompt-converters.js`. `none` stands for the empty setting.
const MODES: [&str; 8] = [
    "none",
    "merge",
    "merge_tools",
    "semi",
    "semi_tools",
    "strict",
    "strict_tools",
    "single",
];

/// The commands over the chat completion preset the settings select: which
/// of its prompt entries go into the request, and what the server does to
/// the messages before they leave.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["getpromptentry", "getpromptentries"],
        shape: Shape::NONE,
        named: &[
            Arg::text("identifier").of(ArgKind::List),
            Arg::text("name").of(ArgKind::List),
            Arg::text("return").among(&["simple", "list", "dict"]),
        ],
        act: Act::Now(get_entries),
    },
    Command {
        names: &["setpromptentry", "setpromptentries"],
        shape: Shape::WHOLE,
        named: &[
            Arg::text("identifier").of(ArgKind::List),
            Arg::text("name").of(ArgKind::List),
        ],
        act: Act::Now(set_entries),
    },
    Command {
        names: &["prompt-post-processing", "ppp"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(post_processing),
    },
];

/// What a prompt entry command was asked about: the entries named by
/// `identifier=`, then those named by `name=`, each kept only when the preset
/// holds a prompt of that identifier, and without repeats so that a toggle
/// flips each entry once.
fn asked(call: &Call<'_, '_>, preset: &Preset) -> Vec<String> {
    let mut wanted = Vec::new();
    for identifier in listed(call, "identifier") {
        if preset.prompt(&identifier).is_some() {
            wanted.push(identifier);
        }
    }
    for name in listed(call, "name") {
        let found = preset
            .prompts
            .iter()
            .filter(|prompt| prompt.name == name)
            .map(|prompt| prompt.identifier.clone());
        wanted.extend(found);
    }
    wanted.dedup_by(|one, other| one == other);
    wanted
}

/// The named argument `key` as a list: a JSON array of them, else the one
/// value it holds, as SillyTavern's `parseArgs` reads it.
fn listed(call: &Call<'_, '_>, key: &str) -> Vec<String> {
    let Some(given) = call.named.text(key) else {
        return Vec::new();
    };
    match serde_json::from_str::<Json>(&given) {
        Ok(Json::Array(items)) => items
            .iter()
            .map(crate::extensions::script::run::value::from_json)
            .collect(),
        _ => vec![given],
    }
}

/// `/getpromptentry identifier=x` answers whether the prompt entries named
/// are on. `return=` says how: `simple` answers one state alone, `list` a
/// JSON array of them and `dict` a JSON object by identifier. `simple`
/// answers a dict for several identifiers and a list for several names, as
/// SillyTavern's does.
fn get_entries(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let preset = selected(call)?;
    let states: Vec<(String, bool)> = asked(call, &preset)
        .into_iter()
        .filter_map(|identifier| {
            let entry = preset
                .order()
                .iter()
                .find(|entry| entry.identifier == identifier)?;
            Some((identifier, entry.enabled))
        })
        .collect();
    let shape = call.named.text("return").unwrap_or_default();
    let shape = match shape.as_str() {
        "simple" | "" if states.len() > 1 => {
            if call.named.has("identifier") {
                "dict"
            } else {
                "list"
            }
        }
        other => other,
    };
    Ok(Value::Text(match shape {
        "list" => Json::Array(states.iter().map(|(_, on)| Json::Bool(*on)).collect()).to_string(),
        "dict" => Json::Object(
            states
                .iter()
                .map(|(id, on)| (id.clone(), Json::Bool(*on)))
                .collect::<Map<String, Json>>(),
        )
        .to_string(),
        _ => states
            .first()
            .map(|(_, on)| on.to_string())
            .unwrap_or_default(),
    }))
}

/// `/setpromptentry identifier=x off` turns the prompt entries named on or
/// off. An argument that reads as neither, `toggle` among them, flips each
/// entry. It answers nothing, as SillyTavern's does.
fn set_entries(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let wanted = given(call).unwrap_or_default();
    let mut preset = selected(call)?;
    let entries = asked(call, &preset);
    if entries.is_empty() {
        return Ok(Value::default());
    }
    let order = order_of(&mut preset);
    for identifier in entries {
        let Some(entry) = order
            .iter_mut()
            .find(|entry| entry.identifier == identifier)
        else {
            continue;
        };
        entry.enabled = if is_on(&wanted) {
            true
        } else if is_off(&wanted) {
            false
        } else {
            !entry.enabled
        };
    }
    save(call, &preset)?;
    Ok(Value::default())
}

/// `/prompt-post-processing single` sets what the server does to the messages
/// before they leave, and with nothing answers the mode in force, `none`
/// when the preset names none.
fn post_processing(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let mut preset = selected(call)?;
    let Some(wanted) = given(call) else {
        let held = preset
            .unknown
            .get(PROCESSING)
            .and_then(Json::as_str)
            .unwrap_or_default();
        return Ok(Value::Text(if held.is_empty() {
            "none".to_owned()
        } else {
            held.to_owned()
        }));
    };
    let wanted = wanted.trim().to_lowercase();
    if !MODES.contains(&wanted.as_str()) {
        return Err(Error::refused(format!(
            "{wanted:?} is no post-processing mode; the modes are {}",
            MODES.join(", ")
        )));
    }
    let kept = if wanted == "none" { "" } else { &wanted };
    preset
        .unknown
        .insert(PROCESSING.to_owned(), Json::from(kept));
    save(call, &preset)?;
    Ok(Value::Text(kept.to_owned()))
}

/// The order SillyTavern's prompt manager reads, made when the preset
/// carries none for that character.
fn order_of(preset: &mut Preset) -> &mut Vec<crate::store::presets::chat_completion::OrderEntry> {
    if !preset
        .prompt_order
        .iter()
        .any(|list| list.character_id == ORDER_CHARACTER)
    {
        let order = preset.order().to_vec();
        preset.prompt_order.push(PromptOrder {
            character_id: ORDER_CHARACTER,
            order,
        });
    }
    &mut preset
        .prompt_order
        .iter_mut()
        .find(|list| list.character_id == ORDER_CHARACTER)
        .expect("the order was just put there")
        .order
}

/// The chat completion preset the settings select.
fn selected(call: &Call<'_, '_>) -> Result<Preset, Error> {
    let name = name_of(call)?;
    let fields = folder(call).read(&name).map_err(refused)?;
    Ok(Preset::from_fields(&fields))
}

/// Writes the preset back under the name the settings select.
fn save(call: &Call<'_, '_>, preset: &Preset) -> Result<(), Error> {
    let name = name_of(call)?;
    folder(call)
        .save(&name, &preset.to_fields())
        .map_err(refused)
}

fn name_of(call: &Call<'_, '_>) -> Result<String, Error> {
    settings(call)?
        .preset()
        .map(str::to_owned)
        .ok_or_else(|| Error::refused("no chat completion preset is selected"))
}

fn folder<'a>(call: &'a Call<'_, '_>) -> Folder<'a> {
    Folder::new(call.run.state().data(), Kind::OpenAiSettings)
}
