//! The speech settings, which taverne keeps in `settings.json` under
//! `extension_settings.tts`, the same place and the same names as
//! SillyTavern's `tts` extension
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/tts/index.js>),
//! with the `System` provider's own keys under `System`
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/tts/system.js>).
//! The browser speaks with its own voices and does the listening;
//! `POST /api/speech` synthesizes with the `OpenAI Compatible` provider.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use axum::extract::State;
use axum::http::header;
use axum::response::IntoResponse;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::{Code, Error, Failure, Json};
use crate::api::state::Shared;
use crate::provider::http;
use crate::provider::key::Key;
use crate::store::settings::file::Settings;

const AT: [&str; 2] = ["extension_settings", "tts"];

/// The key the `System` provider's own settings are under, which is the
/// provider's name.
const SYSTEM: &str = "System";
const OPENAI_COMPATIBLE: &str = "OpenAI Compatible";
const DEFAULT_OPENAI_URL: &str = "https://api.openai.com/v1/audio/speech";
const DEFAULT_OPENAI_MODEL: &str = "tts-1";
const DEFAULT_OPENAI_VOICE: &str = "alloy";
const DEFAULT_VOICE_KEY: &str = "[Default Voice]";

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
    /// Which provider speaks: `System`, the browser's own voices, or
    /// `OpenAI Compatible`, the server `POST /api/speech` asks.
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
    /// OpenAI-compatible server-side speech settings (OpenAI, Kokoro-FastAPI, Speaches, etc.).
    #[serde(rename = "OpenAI Compatible", skip_serializing_if = "Option::is_none")]
    pub openai_compatible: Option<OpenAi>,
}

/// Settings for an OpenAI-compatible `/audio/speech` TTS server, stored under
/// SillyTavern's `OpenAI Compatible` provider key using only its `defaultSettings`
/// fields (`provider_endpoint`, `model`, `voiceMap`).
#[derive(Debug, Default, Deserialize, Serialize, ToSchema)]
#[schema(as = speech::OpenAi)]
#[serde(deny_unknown_fields)]
pub struct OpenAi {
    /// Full speech endpoint URL, e.g. `https://api.openai.com/v1/audio/speech`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_endpoint: Option<String>,
    /// Speech model id, e.g. `tts-1` or `kokoro`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Per-character voice mapping (`[Default Voice]` sets the default voice).
    #[serde(rename = "voiceMap", skip_serializing_if = "Option::is_none")]
    pub voice_map: Option<BTreeMap<String, String>>,
}

/// Request to synthesize spoken audio on the server.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = speech::Spoken)]
#[serde(deny_unknown_fields)]
pub struct Spoken {
    pub text: String,
    #[serde(default)]
    pub voice: Option<String>,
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

fn openai_settings(held: &Map<String, Value>) -> Value {
    let inner = held
        .get(OPENAI_COMPATIBLE)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let str_or = |key: &str, fallback: &str| {
        inner
            .get(key)
            .and_then(Value::as_str)
            .filter(|value| !value.trim().is_empty())
            .unwrap_or(fallback)
            .to_owned()
    };
    json!({
        "provider_endpoint": str_or("provider_endpoint", DEFAULT_OPENAI_URL),
        "model": str_or("model", DEFAULT_OPENAI_MODEL),
        "voiceMap": voices(inner.get("voiceMap")),
    })
}

/// Every setting, each at SillyTavern's default where the file holds none.
fn view(settings: &Settings) -> Map<String, Value> {
    let held = held(settings);
    let mut answer: Map<String, Value> = DEFAULTS
        .iter()
        .map(|(key, default)| (key.clone(), one(&held, key, default)))
        .collect();
    answer.insert(SYSTEM.to_owned(), system(&held));
    answer.insert(OPENAI_COMPATIBLE.to_owned(), openai_settings(&held));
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
        settings.merge_at(&AT, changed);
        Ok(())
    })?;
    shown(&shared)
}

fn is_openai_host(url: &reqwest::Url) -> bool {
    url.scheme() == "https" && url.host_str() == Some("api.openai.com")
}

fn tts_key(shared: &Shared, url: &reqwest::Url) -> Result<Option<Key>, Error> {
    let secrets = shared.secrets()?;
    let picked = if is_openai_host(url) {
        shared.pick_key("OPENAI_API_KEY", secrets.active("api_key_openai"))
    } else {
        shared.pick_key(
            "CUSTOM_OPENAI_TTS_API_KEY",
            secrets.active("api_key_custom_openai_tts"),
        )
    };
    Ok(picked.map(|(key, _)| key))
}

/// Synthesizes spoken audio via the configured OpenAI-compatible `/audio/speech` endpoint.
#[utoipa::path(
    post,
    path = "/speech",
    operation_id = "synthesizeSpeech",
    tag = "speech",
    request_body = Spoken,
    responses(
        (status = OK, description = "Synthesized audio stream.", content_type = "audio/mpeg", body = Vec<u8>),
        (status = BAD_REQUEST, description = "Empty text or invalid speech configuration.", body = Failure),
        (status = BAD_GATEWAY, description = "The speech server failed.", body = Failure),
    ),
)]
async fn synthesize(
    State(shared): State<Shared>,
    Json(spoken): Json<Spoken>,
) -> Result<impl IntoResponse, Error> {
    if spoken.text.trim().is_empty() {
        return Err(Error::new(Code::BadRequest, "speech text cannot be empty"));
    }
    let cfg = openai_settings(&held(&shared.settings()?));
    let raw_url = cfg["provider_endpoint"]
        .as_str()
        .unwrap_or(DEFAULT_OPENAI_URL);
    let parsed_url = reqwest::Url::parse(raw_url)
        .map_err(|_| Error::new(Code::BadRequest, "invalid speech endpoint URL"))?;
    if !matches!(parsed_url.scheme(), "http" | "https") {
        return Err(Error::new(
            Code::BadRequest,
            "speech endpoint URL must use http or https",
        ));
    }
    let model = cfg["model"].as_str().unwrap_or(DEFAULT_OPENAI_MODEL);
    let voice = spoken
        .voice
        .as_deref()
        .filter(|v| !v.trim().is_empty())
        .or_else(|| {
            cfg["voiceMap"]
                .get(DEFAULT_VOICE_KEY)
                .and_then(Value::as_str)
                .filter(|v| !v.trim().is_empty())
        })
        .unwrap_or(DEFAULT_OPENAI_VOICE);
    let key = tts_key(&shared, &parsed_url)?;
    let client = http::Client::with_policy(shared.outbound_policy());
    let mut request = client
        .post_url(parsed_url)
        .map_err(|blocked| Error::new(Code::BadRequest, blocked.to_string()))?
        .json(&json!({
            "model": model,
            "input": spoken.text,
            "voice": voice,
            "response_format": "mp3",
        }));
    if let Some(ref key) = key
        && !key.is_empty()
    {
        request = request.header(header::AUTHORIZATION, key.bearer());
    }
    let response = request.send().await.map_err(|error| {
        let message = key.as_ref().map_or_else(
            || error.to_string(),
            |secret| secret.redact(&error.to_string()),
        );
        Error::new(Code::Upstream, format!("speech request failed: {message}"))
    })?;
    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        let clean = match key.as_ref() {
            Some(secret) => secret.redact(&body),
            None => body,
        };
        return Err(Error::new(
            Code::Upstream,
            format!("speech server answered {status}: {clean}"),
        ));
    }
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("audio/mpeg")
        .to_owned();
    let bytes = response
        .bytes()
        .await
        .map_err(|error| Error::new(Code::Upstream, format!("speech body failed: {error}")))?;
    Ok(([(header::CONTENT_TYPE, content_type)], bytes))
}

/// The routes over the speech settings and server-side synthesis.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(show, change))
        .routes(routes!(synthesize))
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
