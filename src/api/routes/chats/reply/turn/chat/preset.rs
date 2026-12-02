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
use crate::store::settings::profiles::source::{Source, model_key};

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
    pub(in crate::api::routes::chats::reply) fn of(fields: &Map<String, Value>) -> Self {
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

/// The model to ask: `asked`, else the model the settings keep for the
/// connected source, which a connection profile or the connection settings
/// set, else the preset's for that source.
pub(in crate::api::routes::chats::reply) fn model_of(
    asked: Option<String>,
    settings: &Settings,
    fields: &Map<String, Value>,
) -> Result<String, Error> {
    let chosen = |model: &String| !model.is_empty() && model != ACCOUNT_MODEL;
    let source = Source::read(settings).ok();
    let key = model_key(
        source
            .as_ref()
            .map_or("openrouter", |source| source.service.slug()),
    );
    asked
        .filter(chosen)
        .or_else(|| source.and_then(|source| source.model).filter(chosen))
        .or_else(|| text_of(fields, &key).filter(chosen))
        .ok_or_else(|| {
            Error::new(
                Code::BadRequest,
                "no model is chosen: pick one from the model list",
            )
        })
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
