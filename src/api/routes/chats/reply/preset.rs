//! The selected chat completion preset, as a turn reads it: its fields, the
//! builder's settings, the samplers, the reasoning effort it asks for, and
//! which media go to the model.

use serde_json::{Map, Value};

use crate::api::error::{Code, Error};
use crate::api::state::Shared;
use crate::prompt::build::chat_completion;
use crate::provider::backend::{Detail, Effort, Sampling};
use crate::store::data_dir::Kind as Folder;
use crate::store::presets::chat_completion::Preset;
use crate::store::presets::folder::Folder as Presets;
use crate::store::settings::file::Settings;

/// Which media the preset sends to a model that takes them:
/// `image_inlining`, `video_inlining` and `audio_inlining` of SillyTavern's
/// `oai_settings`, each off unless the preset turns it on, and
/// `inline_image_quality`.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Inlining {
    pub image: bool,
    pub video: bool,
    pub audio: bool,
    pub detail: Detail,
}

impl Inlining {
    pub(super) fn of(fields: &Map<String, Value>) -> Self {
        let switch = |key: &str| fields.get(key).and_then(Value::as_bool).unwrap_or(false);
        Self {
            image: switch("image_inlining"),
            video: switch("video_inlining"),
            audio: switch("audio_inlining"),
            detail: match fields.get("inline_image_quality").and_then(Value::as_str) {
                Some("low") => Detail::Low,
                Some("high") => Detail::High,
                _ => Detail::Auto,
            },
        }
    }
}

/// The fields of the preset the settings select.
pub(super) fn preset_fields(
    shared: &Shared,
    settings: &Settings,
) -> Result<Map<String, Value>, Error> {
    let name = settings.preset().ok_or_else(|| {
        Error::new(
            Code::BadRequest,
            "no chat completion preset is selected: pick one",
        )
    })?;
    Ok(Presets::new(shared.data(), Folder::OpenAiSettings).read(name)?)
}

pub(super) fn text_of(fields: &Map<String, Value>, key: &str) -> Option<String> {
    fields.get(key).and_then(Value::as_str).map(str::to_owned)
}

/// The builder's settings: the preset's own formats, and the `power_user`
/// switches the settings hold.
pub(super) fn builder_settings(
    fields: &Map<String, Value>,
    settings: &Settings,
) -> chat_completion::Settings {
    let defaults = chat_completion::Settings::default();
    let text = |key: &str, default: String| text_of(fields, key).unwrap_or(default);
    let switch = |key: &str, default: bool| {
        settings
            .at(&["power_user", key])
            .and_then(Value::as_bool)
            .unwrap_or(default)
    };
    chat_completion::Settings {
        wi_format: text("wi_format", defaults.wi_format),
        scenario_format: text("scenario_format", defaults.scenario_format),
        personality_format: text("personality_format", defaults.personality_format),
        new_chat_prompt: text("new_chat_prompt", defaults.new_chat_prompt),
        new_group_chat_prompt: text("new_group_chat_prompt", defaults.new_group_chat_prompt),
        new_example_chat_prompt: text("new_example_chat_prompt", defaults.new_example_chat_prompt),
        group_nudge_prompt: text("group_nudge_prompt", defaults.group_nudge_prompt),
        names: fields
            .get("names_behavior")
            .and_then(Value::as_i64)
            .map_or(defaults.names, chat_completion::history::Names::of_number),
        send_if_empty: text("send_if_empty", defaults.send_if_empty),
        prefer_character_prompt: switch(
            "prefer_character_prompt",
            defaults.prefer_character_prompt,
        ),
        prefer_character_jailbreak: switch(
            "prefer_character_jailbreak",
            defaults.prefer_character_jailbreak,
        ),
        collapse_newlines: switch("collapse_newlines", defaults.collapse_newlines),
        pin_examples: switch("pin_examples", defaults.pin_examples),
        history_step: defaults.history_step,
    }
}

/// The preset's samplers, as SillyTavern sends them to OpenRouter.
pub(super) fn sampling(preset: &Preset) -> Sampling {
    Sampling {
        temperature: Some(preset.temperature),
        top_p: Some(preset.top_p),
        top_k: u32::try_from(preset.top_k).ok(),
        min_p: Some(preset.min_p),
        top_a: Some(preset.top_a),
        repetition_penalty: Some(preset.repetition_penalty),
        frequency_penalty: Some(preset.frequency_penalty),
        presence_penalty: Some(preset.presence_penalty),
        max_tokens: u32::try_from(preset.openai_max_tokens).ok(),
        ..Sampling::default()
    }
}

/// `reasoning_effort` of the preset, when it names an effort to ask for.
pub(super) fn effort(fields: &Map<String, Value>) -> Option<Effort> {
    match fields.get("reasoning_effort").and_then(Value::as_str)? {
        "low" | "min" => Some(Effort::Low),
        "medium" => Some(Effort::Medium),
        "high" | "max" => Some(Effort::High),
        _ => None,
    }
}
