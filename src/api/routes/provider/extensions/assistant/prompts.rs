//! The prompts of the selected chat completion preset, which the assistant
//! reads so that what it writes fits the prompt it goes into.

use serde_json::{Value, json};

use super::tools::{Ran, Refusal, tool};
use crate::api::routes::chats::reply::preset_fields;
use crate::api::state::Shared;
use crate::provider::backend::Tool;
use crate::store::presets::chat_completion::{ORDER_CHARACTER, Preset};

/// The tools this area offers.
pub(super) fn tools() -> Vec<Tool> {
    vec![tool(
        "read_prompts",
        "Reads the selected chat completion preset: its name and its prompts in the order they are sent, each with whether it is on. A marker stands where the app puts something it fills in, such as the character's description or the chat history.",
        json!({"type": "object", "properties": {}}),
    )]
}

/// Runs `name` when it is one of this area's tools.
pub(super) fn run(shared: &Shared, name: &str, _arguments: &Value) -> Option<Result<Ran, Refusal>> {
    (name == "read_prompts").then(|| read(shared))
}

fn read(shared: &Shared) -> Result<Ran, Refusal> {
    let settings = shared.settings()?;
    let name = settings.preset().unwrap_or_default().to_owned();
    let preset = Preset::from_fields(&preset_fields(shared, &settings)?);
    let order = preset
        .prompt_order
        .iter()
        .find(|order| order.character_id == ORDER_CHARACTER)
        .map(|order| order.order.clone())
        .unwrap_or_default();
    let prompts: Vec<Value> = order
        .iter()
        .filter_map(|entry| {
            let prompt = preset
                .prompts
                .iter()
                .find(|prompt| prompt.identifier == entry.identifier)?;
            Some(if prompt.marker {
                json!({"identifier": prompt.identifier, "name": prompt.name, "marker": true, "enabled": entry.enabled})
            } else {
                json!({
                    "identifier": prompt.identifier,
                    "name": prompt.name,
                    "role": prompt.role,
                    "content": prompt.content,
                    "enabled": entry.enabled,
                })
            })
        })
        .collect();
    let shown = format!("Read the prompts of {name}");
    Ok(Ran::read(
        json!({"preset": name, "prompts": prompts}),
        shown,
    ))
}
