//! The selected chat completion preset: its prompts and its samplers, read
//! and proposed, so that what the assistant writes fits the prompt it goes
//! into.

use serde_json::{Map, Value, json};

use super::super::change::{Applied, Field, Target};
use super::super::fields::{self, Spec, flag, number, text, whole};
use super::super::tools::{Ran, Refusal, tool};
use crate::api::error::{Code, Error};
use crate::api::state::Shared;
use crate::provider::backend::Tool;
use crate::store::data_dir::Kind as Folder;
use crate::store::presets::chat_completion::ORDER_CHARACTER;
use crate::store::presets::folder::Folder as Presets;

const ROLES: &[&str] = &["system", "user", "assistant"];
const INJECTION_POSITIONS: &[i64] = &[0, 1];

/// The fields of one prompt. `enabled` is not the prompt's own: the preset's
/// prompt order holds it.
const PROMPT: Spec = &[
    text("name").description("Prompt display name."),
    text("role")
        .default_text("system")
        .choices(ROLES)
        .description("Message role: system, user or assistant."),
    text("content").description("Prompt body; supports {{char}} and {{user}} macros."),
    flag("enabled")
        .default_flag(true)
        .description("Whether the prompt is enabled in the prompt order."),
    whole("injection_position")
        .default_whole(0)
        .allowed(INJECTION_POSITIONS)
        .description("0 where the order puts it, 1 injected inside chat at injection_depth."),
    whole("injection_depth")
        .default_whole(4)
        .description("Chat depth when injection_position is 1."),
    whole("injection_order")
        .default_whole(100)
        .description("Ordering among prompts injected at the same depth."),
    flag("forbid_overrides").description("Prevent a character card from overriding this prompt."),
];

/// The samplers and lengths of the preset, by the names and SillyTavern
/// defaults its file gives them.
const SAMPLERS: Spec = &[
    number("temperature")
        .default_number(1.0)
        .description("Sampling temperature."),
    number("top_p")
        .default_number(1.0)
        .description("Nucleus sampling top_p."),
    whole("top_k").description("Top-K sampling (0 to disable)."),
    number("min_p").description("Min-P sampling threshold."),
    number("frequency_penalty").description("Frequency penalty."),
    number("presence_penalty").description("Presence penalty."),
    number("repetition_penalty")
        .default_number(1.0)
        .description("Repetition penalty (1.0 to disable)."),
    whole("openai_max_context")
        .default_whole(4095)
        .description("Maximum context length in tokens."),
    whole("openai_max_tokens")
        .default_whole(300)
        .description("Maximum reply length in tokens."),
    text("assistant_prefill").description("Optional assistant prefill text."),
];

pub(in super::super) fn tools() -> Vec<Tool> {
    vec![
        tool(
            "read_prompts",
            "Reads the selected chat completion preset: its name, its samplers and its prompts in the order they are sent, each with its identifier, enabled state, and injection settings. A marker stands where the app puts something it fills in, such as the character's description or the chat history.",
            json!({"type": "object", "properties": {}}),
        ),
        tool(
            "propose_prompt",
            "Proposes a new prompt for the selected preset, or changes to one of its prompts. A marker takes only `enabled`. A new prompt needs a non-empty `name`. role is system, user or assistant. Nothing is saved until the user applies it.",
            json!({
                "type": "object",
                "properties": {
                    "identifier": {"type": "string", "description": "The prompt to change. Leave it out for a new prompt, which goes last in the order."},
                    "summary": {"type": "string", "description": "One sentence on what the proposal does."},
                    "fields": fields::properties(PROMPT),
                },
                "required": ["summary", "fields"],
            }),
        ),
        tool(
            "propose_preset_settings",
            "Proposes changes to the selected preset's samplers and lengths: temperature, top_p, top_k, min_p, the penalties, the context and reply length in tokens, and the assistant prefill. Nothing is saved until the user applies it.",
            json!({
                "type": "object",
                "properties": {
                    "summary": {"type": "string", "description": "One sentence on what the proposal does."},
                    "fields": fields::properties(SAMPLERS),
                },
                "required": ["summary", "fields"],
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
        "read_prompts" => read(shared),
        "propose_prompt" => propose_prompt(shared, arguments),
        "propose_preset_settings" => propose_samplers(shared, arguments),
        _ => return None,
    };
    Some(ran)
}

fn presets(shared: &Shared) -> Presets<'_> {
    Presets::new(shared.data(), Folder::OpenAiSettings)
}

/// The name of the currently selected chat completion preset, if any.
pub(in super::super) fn active_preset_name(shared: &Shared) -> Option<String> {
    shared
        .settings()
        .ok()
        .and_then(|settings| settings.preset().map(str::to_owned))
}

/// The selected preset's `openai_max_context` token limit, when configured.
pub(in super::super) fn active_context_limit(shared: &Shared) -> Option<usize> {
    let (_, file) = selected(shared).ok()?;
    file.get("openai_max_context")
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .filter(|n| *n > 0)
}

/// The selected preset's name and its file.
fn selected(shared: &Shared) -> Result<(String, Map<String, Value>), Error> {
    let settings = shared.settings()?;
    let name = settings
        .preset()
        .ok_or_else(|| Error::new(Code::BadRequest, "no chat completion preset is selected"))?
        .to_owned();
    let fields = presets(shared).read(&name)?;
    Ok((name, fields))
}

fn order_of(preset: &Map<String, Value>) -> Vec<(String, bool)> {
    preset
        .get("prompt_order")
        .and_then(Value::as_array)
        .and_then(|orders| {
            orders.iter().find(|order| {
                order.get("character_id").and_then(Value::as_i64) == Some(ORDER_CHARACTER)
            })
        })
        .and_then(|order| order.get("order"))
        .and_then(Value::as_array)
        .map(|entries| {
            entries
                .iter()
                .filter_map(|entry| {
                    let identifier = entry.get("identifier")?.as_str()?.to_owned();
                    let enabled = entry
                        .get("enabled")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    Some((identifier, enabled))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn prompt_of<'a>(
    preset: &'a Map<String, Value>,
    identifier: &str,
) -> Option<&'a Map<String, Value>> {
    preset
        .get("prompts")
        .and_then(Value::as_array)?
        .iter()
        .filter_map(Value::as_object)
        .find(|prompt| prompt.get("identifier").and_then(Value::as_str) == Some(identifier))
}

fn marker(prompt: &Map<String, Value>) -> bool {
    prompt
        .get("marker")
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// One prompt as the assistant sees it, `enabled` from the order.
fn shown_prompt(preset: &Map<String, Value>, identifier: &str) -> Option<Map<String, Value>> {
    let prompt = prompt_of(preset, identifier)?;
    let mut shown = fields::view(PROMPT, prompt);
    let enabled = order_of(preset)
        .into_iter()
        .find(|(found, _)| found == identifier)
        .is_some_and(|(_, enabled)| enabled);
    shown.insert("enabled".to_owned(), json!(enabled));
    Some(shown)
}

fn read(shared: &Shared) -> Result<Ran, Refusal> {
    let (name, preset) = selected(shared)?;
    let prompts: Vec<Value> = order_of(&preset)
        .iter()
        .filter_map(|(identifier, _)| {
            let held = prompt_of(&preset, identifier)?;
            let mut shown = shown_prompt(&preset, identifier)?;
            shown.insert("identifier".to_owned(), json!(identifier));
            if marker(held) {
                shown.remove("content");
                shown.remove("role");
                shown.remove("injection_position");
                shown.remove("injection_depth");
                shown.remove("injection_order");
                shown.remove("forbid_overrides");
                shown.insert("marker".to_owned(), json!(true));
            }
            Some(Value::Object(shown))
        })
        .collect();
    Ok(Ran::read(
        json!({"preset": name, "samplers": fields::view(SAMPLERS, &preset), "prompts": prompts}),
        format!("Read the prompts of {name}"),
    ))
}

fn propose_prompt(shared: &Shared, arguments: &Value) -> Result<Ran, Refusal> {
    let (summary, given) = super::proposal_of(arguments)?;
    let (preset, file) = selected(shared)?;
    let identifier = super::opt_text(arguments, "identifier");
    let held = match &identifier {
        Some(identifier) => {
            let prompt = prompt_of(&file, identifier)
                .ok_or_else(|| Refusal(format!("{preset} has no prompt {identifier:?}")))?;
            if marker(prompt) && given.keys().any(|key| key != "enabled") {
                return Err(Refusal(format!(
                    "{identifier} is a marker: only `enabled` can change"
                )));
            }
            shown_prompt(&file, identifier)
        }
        None => None,
    };
    let name_blank = given
        .get("name")
        .and_then(Value::as_str)
        .is_some_and(|name| name.trim().is_empty());
    if held.is_none() && (!given.contains_key("name") || name_blank) {
        return Err(Refusal::from("a new prompt needs a non-empty `name`"));
    }
    let fields = fields::proposed(PROMPT, held.as_ref(), given)?;
    let title = held
        .as_ref()
        .or(Some(given))
        .and_then(|prompt| prompt.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("a prompt")
        .to_owned();
    Ok(Ran::proposed(
        Target::Prompt { preset, identifier },
        title,
        summary,
        fields,
    ))
}

fn propose_samplers(shared: &Shared, arguments: &Value) -> Result<Ran, Refusal> {
    let (summary, given) = super::proposal_of(arguments)?;
    let (preset, file) = selected(shared)?;
    let fields = fields::proposed(SAMPLERS, Some(&fields::view(SAMPLERS, &file)), given)?;
    Ok(Ran::proposed(
        Target::Preset {
            preset: preset.clone(),
        },
        preset,
        summary,
        fields,
    ))
}

/// Writes the chosen fields of the prompt `identifier` of `preset`, or adds
/// a new prompt, last in the order.
pub(in super::super) fn apply_prompt(
    shared: &Shared,
    preset: &str,
    identifier: Option<&str>,
    fields: &[Field],
) -> Result<Applied, Error> {
    let mut file = presets(shared).read(preset)?;
    if let Some(id) = identifier {
        let prompt =
            prompt_of(&file, id).ok_or_else(|| Error::new(Code::NotFound, "the prompt is gone"))?;
        if marker(prompt) && fields.iter().any(|field| field.key != "enabled") {
            return Err(Error::new(
                Code::BadRequest,
                format!("{id} is a marker: only `enabled` can change"),
            ));
        }
    }
    let held = identifier.and_then(|identifier| shown_prompt(&file, identifier));
    let mut afters = fields::chosen(PROMPT, held.as_ref(), fields)?;
    super::require_text(
        &afters,
        "name",
        held.is_none(),
        "a new prompt needs a `name`",
    )?;
    let enabled = afters.remove("enabled").and_then(|value| value.as_bool());
    let identifier = identifier.map_or_else(super::super::fields::fresh_id, str::to_owned);
    let prompts = array_at(&mut file, "prompts");
    match prompts
        .iter_mut()
        .filter_map(Value::as_object_mut)
        .find(|prompt| {
            prompt.get("identifier").and_then(Value::as_str) == Some(identifier.as_str())
        }) {
        Some(prompt) => prompt.extend(afters),
        None => {
            let mut prompt = json!({
                "identifier": identifier, "name": "", "role": "system", "content": "",
                "system_prompt": false, "marker": false,
                "injection_position": 0, "injection_depth": 4, "injection_order": 100,
                "forbid_overrides": false,
            })
            .as_object()
            .cloned()
            .unwrap_or_default();
            prompt.extend(afters);
            prompts.push(Value::Object(prompt));
        }
    }
    if held.is_none() || enabled.is_some() {
        set_enabled(&mut file, &identifier, enabled.unwrap_or(true));
    }
    presets(shared).save(preset, &file)?;
    Ok(Applied {
        target: preset.to_owned(),
    })
}

/// Writes the chosen samplers of `preset`.
pub(in super::super) fn apply_samplers(
    shared: &Shared,
    preset: &str,
    fields: &[Field],
) -> Result<Applied, Error> {
    let mut file = presets(shared).read(preset)?;
    let afters = fields::chosen(SAMPLERS, Some(&fields::view(SAMPLERS, &file)), fields)?;
    file.extend(afters);
    presets(shared).save(preset, &file)?;
    Ok(Applied {
        target: preset.to_owned(),
    })
}

fn array_at<'a>(file: &'a mut Map<String, Value>, key: &str) -> &'a mut Vec<Value> {
    let slot = file.entry(key).or_insert_with(|| json!([]));
    if !slot.is_array() {
        *slot = json!([]);
    }
    match slot {
        Value::Array(items) => items,
        _ => unreachable!("the slot was made an array"),
    }
}

/// Turns `identifier` on or off in the order SillyTavern reads, adding it last
/// when the order lacks it.
fn set_enabled(file: &mut Map<String, Value>, identifier: &str, enabled: bool) {
    let orders = array_at(file, "prompt_order");
    let at = orders.iter().position(|order| {
        order.get("character_id").and_then(Value::as_i64) == Some(ORDER_CHARACTER)
    });
    let at = at.unwrap_or_else(|| {
        orders.push(json!({"character_id": ORDER_CHARACTER, "order": []}));
        orders.len() - 1
    });
    let Some(order) = orders[at].as_object_mut() else {
        return;
    };
    let entries = array_at(order, "order");
    match entries
        .iter_mut()
        .find(|entry| entry.get("identifier").and_then(Value::as_str) == Some(identifier))
    {
        Some(entry) => entry["enabled"] = json!(enabled),
        None => entries.push(json!({"identifier": identifier, "enabled": enabled})),
    }
}
