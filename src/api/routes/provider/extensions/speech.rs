//! The speech settings, which taverne keeps in `settings.json` under
//! `extension_settings.tts`, the same place and the same names as
//! SillyTavern's `tts` extension
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/tts/index.js>),
//! with the `System` provider's own keys under `System`
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/tts/system.js>).
//! Speaking and listening themselves happen in the browser, so there is
//! nothing here but what is stored.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use axum::extract::State;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::{Error, Failure, Json};
use crate::api::state::Shared;
use crate::store::settings::file::Settings;

const AT: [&str; 2] = ["extension_settings", "tts"];

/// The key the `System` provider's own settings are under, which is the
/// provider's name.
const SYSTEM: &str = "System";

/// The speech settings, under the names SillyTavern's `extension_settings.tts`
/// gives them. An answer carries every one; a change carries only the ones it
/// changes, and keys taverne knows nothing about, other providers' among
/// them, stay in the file as they are.
#[derive(Debug, Default, Deserialize, Serialize, ToSchema)]
#[schema(as = speech::Settings)]
#[serde(deny_unknown_fields)]
pub struct Speech {
    /// Whether the chat offers to speak at all.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// Which provider speaks. taverne speaks with the browser's own voices,
    /// `System`, whatever this names.
    #[serde(rename = "currentProvider", skip_serializing_if = "Option::is_none")]
    pub current_provider: Option<String>,
    /// Whether each reply is read aloud as it arrives.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_generation: Option<bool>,
    /// Whether what the user sends is read aloud too.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub narrate_user: Option<bool>,
    /// Whether only what stands inside quotes is read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub narrate_quoted_only: Option<bool>,
    /// Whether what stands between asterisks is dropped rather than read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub narrate_dialogues_only: Option<bool>,
    /// Whether a message that carries a translation is read in that
    /// translation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub narrate_translated_only: Option<bool>,
    /// Whether the asterisks are left in the text rather than taken out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pass_asterisks: Option<bool>,
    /// Whether a fenced code block is dropped.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skip_codeblocks: Option<bool>,
    /// Whether a tag and everything between it and its close is dropped.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skip_tags: Option<bool>,
    /// What the browser's own voices are set up with.
    #[serde(rename = "System", skip_serializing_if = "Option::is_none")]
    pub system: Option<System>,
}

/// The `System` provider's settings: which of the browser's voices reads for
/// whom, and how fast and how high.
#[derive(Debug, Default, Deserialize, Serialize, ToSchema)]
#[schema(as = speech::System)]
#[serde(deny_unknown_fields)]
pub struct System {
    /// The voice that reads for each character, by the name the browser lists
    /// it under. `[Default Voice]` sends a character to whatever the voice of
    /// that name is, and `disabled` keeps it quiet. A change carries the whole
    /// map, so a character can be taken out of it.
    #[serde(rename = "voiceMap", skip_serializing_if = "Option::is_none")]
    pub voice_map: Option<BTreeMap<String, String>>,
    /// How fast, from 0.1 to 2.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rate: Option<f64>,
    /// How high, from 0 to 2.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pitch: Option<f64>,
}

/// Every flat key taverne reads from `extension_settings.tts`, at the value
/// SillyTavern starts it at. `currentProvider` is `System` rather than
/// SillyTavern's `ElevenLabs`, because the browser's voices are the only ones
/// taverne speaks with, and `enabled` is false because SillyTavern's own
/// default names `ttsEnabled`, which nothing reads.
static DEFAULTS: LazyLock<Map<String, Value>> = LazyLock::new(|| {
    let defaults = json!({
        "enabled": false,
        "currentProvider": SYSTEM,
        "auto_generation": true,
        "narrate_user": false,
        "narrate_quoted_only": false,
        "narrate_dialogues_only": false,
        "narrate_translated_only": false,
        "pass_asterisks": false,
        "skip_codeblocks": false,
        "skip_tags": false,
    });
    match defaults {
        Value::Object(map) => map,
        _ => Map::new(),
    }
});

/// The `System` keys, at the values its `defaultSettings` starts them at.
static SYSTEM_DEFAULTS: LazyLock<Map<String, Value>> = LazyLock::new(|| {
    let defaults = json!({ "voiceMap": {}, "rate": 1.0, "pitch": 1.0 });
    match defaults {
        Value::Object(map) => map,
        _ => Map::new(),
    }
});

fn held(settings: &Settings) -> Map<String, Value> {
    settings
        .at(&AT)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

/// The voice map as an object of names, which is what SillyTavern 1.19.0
/// writes, read as well from the `name:voice,...` text it still accepts.
fn voices(held: Option<&Value>) -> Map<String, Value> {
    match held {
        Some(Value::String(text)) => text
            .split(',')
            .filter_map(|pair| {
                let mut parts = pair.splitn(3, ':');
                let name = parts.next()?.trim();
                let voice = parts.next()?.trim();
                (!name.is_empty() && !voice.is_empty())
                    .then(|| (name.to_owned(), Value::from(voice)))
            })
            .collect(),
        Some(Value::Object(held)) => held
            .iter()
            .filter(|(_, voice)| voice.is_string())
            .map(|(name, voice)| (name.clone(), voice.clone()))
            .collect(),
        _ => Map::new(),
    }
}

/// What `held` holds for `key`, when it is of the default's type, else the
/// default.
fn one(held: &Map<String, Value>, key: &str, default: &Value) -> Value {
    let found = held.get(key);
    let kept = match default {
        Value::Bool(_) => found.filter(|value| value.is_boolean()),
        Value::String(_) => found.filter(|value| value.is_string()),
        Value::Number(_) => found.filter(|value| value.is_number()),
        _ => None,
    };
    kept.unwrap_or(default).clone()
}

fn system(held: &Map<String, Value>) -> Value {
    let inner = held
        .get(SYSTEM)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let mut answer: Map<String, Value> = SYSTEM_DEFAULTS
        .iter()
        .filter(|(key, _)| key.as_str() != "voiceMap")
        .map(|(key, default)| (key.clone(), one(&inner, key, default)))
        .collect();
    answer.insert(
        "voiceMap".to_owned(),
        Value::Object(voices(inner.get("voiceMap"))),
    );
    Value::Object(answer)
}

/// Every setting, each at SillyTavern's default where the file holds none.
fn view(settings: &Settings) -> Map<String, Value> {
    let held = held(settings);
    let mut answer: Map<String, Value> = DEFAULTS
        .iter()
        .map(|(key, default)| (key.clone(), one(&held, key, default)))
        .collect();
    answer.insert(SYSTEM.to_owned(), system(&held));
    answer
}

fn shown(shared: &Shared) -> Result<axum::Json<Map<String, Value>>, Error> {
    Ok(axum::Json(view(&shared.settings()?)))
}

/// The speech settings, each at SillyTavern's default where `settings.json`
/// holds none.
#[utoipa::path(
    get,
    path = "/speech/settings",
    operation_id = "showSpeechSettings",
    tag = "speech",
    responses((status = OK, description = "Every setting.", body = Speech)),
)]
async fn show(State(shared): State<Shared>) -> Result<axum::Json<Map<String, Value>>, Error> {
    shown(&shared)
}

/// Changes the speech settings named, and leaves the rest.
///
/// They are kept in `settings.json` where SillyTavern keeps them, so both read
/// the same. A change under `System` changes only the keys it names, so the
/// voice map survives a change of rate and the other way round, and the
/// settings of a provider taverne cannot speak with are never touched.
#[utoipa::path(
    put,
    path = "/speech/settings",
    operation_id = "changeSpeechSettings",
    tag = "speech",
    request_body = Speech,
    responses(
        (status = OK, description = "Every setting, as it now stands.", body = Speech),
        (status = BAD_REQUEST, description = "A setting taverne does not know, or of the wrong type.", body = Failure),
    ),
)]
async fn change(
    State(shared): State<Shared>,
    Json(changed): Json<Speech>,
) -> Result<axum::Json<Map<String, Value>>, Error> {
    let changed = match serde_json::to_value(changed) {
        Ok(Value::Object(fields)) => fields,
        _ => Map::new(),
    };
    Settings::change::<_, Error>(shared.data(), |settings| {
        let mut held = self::held(settings);
        for (key, value) in changed {
            match (held.get_mut(&key), value) {
                (Some(Value::Object(inner)), Value::Object(value)) => inner.extend(value),
                (_, value) => {
                    held.insert(key, value);
                }
            }
        }
        settings.set(&AT, Value::Object(held));
        Ok(())
    })?;
    shown(&shared)
}

/// The routes over the speech settings.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new().routes(routes!(show, change))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_voice_map_written_as_text_reads_as_an_object() {
        let read = voices(Some(&json!("Ada: Alice , Bob:Daniel,,broken")));
        assert_eq!(
            read,
            *json!({"Ada": "Alice", "Bob": "Daniel"})
                .as_object()
                .unwrap()
        );
    }

    #[test]
    fn a_voice_map_written_as_an_object_keeps_only_its_names() {
        let read = voices(Some(&json!({"Ada": "Alice", "Bob": 7})));
        assert_eq!(read, *json!({"Ada": "Alice"}).as_object().unwrap());
    }
}
