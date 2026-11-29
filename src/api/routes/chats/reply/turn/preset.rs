//! The selected chat completion preset, as a turn reads it: its fields, the
//! builder's settings, and which media go to the model.

use serde_json::{Map, Value};

use crate::api::error::{Code, Error};
use crate::api::state::Shared;
use crate::prompt::build::chat_completion::settings::{self as chat_completion, Bias};
use crate::provider::backend::Detail;
use crate::store::data_dir::Kind as Folder;
use crate::store::presets::chat_completion::Preset;
use crate::store::presets::folder::Folder as Presets;
use crate::store::settings::file::Settings;

/// Which media the preset sends to a model that takes them:
/// `image_inlining`, `video_inlining` and `audio_inlining` of SillyTavern's
/// `oai_settings`, each off unless the preset turns it on, and
/// `inline_image_quality`.
#[derive(Clone, Copy, Debug, Default)]
pub(in crate::api::routes::chats::reply) struct Inlining {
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
pub(in crate::api::routes::chats::reply) fn preset_fields(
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

/// `OR_Website`, the model SillyTavern names for "the one the OpenRouter
/// account picks", which the API itself does not take.
const ACCOUNT_MODEL: &str = "OR_Website";

/// The model to ask: `asked`, else the OpenRouter model the settings'
/// connection names, which a connection profile sets, else the preset's.
pub(in crate::api::routes::chats::reply) fn model_of(
    asked: Option<String>,
    settings: &Settings,
    fields: &Map<String, Value>,
) -> Result<String, Error> {
    let chosen = |model: &String| !model.is_empty() && model != ACCOUNT_MODEL;
    asked
        .filter(chosen)
        .or_else(|| connected_model(settings).filter(chosen))
        .or_else(|| text_of(fields, "openrouter_model").filter(chosen))
        .ok_or_else(|| {
            Error::new(
                Code::BadRequest,
                "no model is chosen: pick one from the model list",
            )
        })
}

/// SillyTavern's `oai_settings.openrouter_model`, while the chat completion
/// source is OpenRouter or unset.
fn connected_model(settings: &Settings) -> Option<String> {
    let source = settings
        .at(&["oai_settings", "chat_completion_source"])
        .and_then(Value::as_str);
    if source.is_some_and(|source| source != "openrouter") {
        return None;
    }
    settings
        .at(&["oai_settings", "openrouter_model"])
        .and_then(Value::as_str)
        .map(str::to_owned)
}

fn text_of(fields: &Map<String, Value>, key: &str) -> Option<String> {
    fields.get(key).and_then(Value::as_str).map(str::to_owned)
}

/// The builder's settings: the preset's own, the `power_user` switches the
/// settings hold, and the entries of the logit bias preset the preset
/// selects, which the settings hold under `oai_settings.bias_presets`.
pub(in crate::api::routes::chats::reply) fn builder_settings(
    preset: &Preset,
    settings: &Settings,
) -> chat_completion::Settings {
    let from_preset = chat_completion::Settings::from_preset(preset);
    let switch = |key: &str, default: bool| {
        settings
            .at(&["power_user", key])
            .and_then(Value::as_bool)
            .unwrap_or(default)
    };
    let logit_bias = settings
        .at(&[
            "oai_settings",
            "bias_presets",
            &from_preset.bias_preset_selected,
        ])
        .and_then(Value::as_array)
        .map(|entries| {
            entries
                .iter()
                .map(|entry| Bias {
                    text: entry["text"].as_str().unwrap_or_default().to_owned(),
                    value: entry["value"].as_f64().unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default();
    chat_completion::Settings {
        prefer_character_prompt: switch(
            "prefer_character_prompt",
            from_preset.prefer_character_prompt,
        ),
        prefer_character_jailbreak: switch(
            "prefer_character_jailbreak",
            from_preset.prefer_character_jailbreak,
        ),
        collapse_newlines: switch("collapse_newlines", from_preset.collapse_newlines),
        pin_examples: switch("pin_examples", from_preset.pin_examples),
        logit_bias,
        ..from_preset
    }
}
