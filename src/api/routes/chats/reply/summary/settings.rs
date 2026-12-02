//! The summary settings, as the API names them: SillyTavern's own
//! `extension_settings.memory` keys, read with every one filled in and
//! changed one key at a time.

use axum::extract::State;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::{Error, Failure, Json};
use crate::api::state::Shared;
use crate::prompt::injection::summary::{self, AT};
use crate::store::settings::file::Settings;

/// The summary settings, under the names SillyTavern's
/// `extension_settings.memory` gives them. An answer carries every one; a
/// change carries only the ones it changes.
#[derive(Debug, Default, Deserialize, Serialize, ToSchema)]
#[schema(as = summary::Settings)]
#[serde(deny_unknown_fields)]
pub struct Options {
    /// `main` summarises with the chat's own model after a reply; `extras`,
    /// SillyTavern's default, and `webllm` summarise nothing here.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// No new summaries, though the last one still goes in.
    #[serde(rename = "memoryFrozen", skip_serializing_if = "Option::is_none")]
    pub memory_frozen: Option<bool>,
    /// The summary prompt goes without the world info entries at a depth.
    #[serde(rename = "SkipWIAN", skip_serializing_if = "Option::is_none")]
    pub skip_wian: Option<bool>,
    /// The instruction, `{{words}}` in it standing for `promptWords`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    /// The text the summary goes in at `{{summary}}`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    /// -1 nowhere, 0 below the main prompt, 2 above it, 1 in the chat at
    /// `depth`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<i64>,
    /// 0 system, 1 user, 2 assistant.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub depth: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scan: Option<bool>,
    /// How long the summary should be, in words.
    #[serde(rename = "promptWords", skip_serializing_if = "Option::is_none")]
    pub prompt_words: Option<i64>,
    /// How many messages call for a new summary; 0 makes none unasked.
    #[serde(rename = "promptInterval", skip_serializing_if = "Option::is_none")]
    pub prompt_interval: Option<i64>,
    /// How many words call for a new summary; 0 never does.
    #[serde(rename = "promptForceWords", skip_serializing_if = "Option::is_none")]
    pub prompt_force_words: Option<i64>,
    /// The reply length the summary is asked with; 0 for the preset's.
    #[serde(
        rename = "overrideResponseLength",
        skip_serializing_if = "Option::is_none"
    )]
    pub override_response_length: Option<i64>,
}

/// The summary settings, each at SillyTavern's default where `settings.json`
/// holds none.
#[utoipa::path(
    get,
    path = "/summary/settings",
    operation_id = "showSummarySettings",
    tag = "summary",
    responses((status = OK, description = "Every setting.", body = Options)),
)]
async fn settings(State(shared): State<Shared>) -> Result<axum::Json<Map<String, Value>>, Error> {
    Ok(axum::Json(summary::view(&shared.settings()?)))
}

/// Changes the summary settings named, and leaves the rest. They are kept in
/// `settings.json` where SillyTavern keeps them.
#[utoipa::path(
    put,
    path = "/summary/settings",
    operation_id = "changeSummarySettings",
    tag = "summary",
    request_body = Options,
    responses(
        (status = OK, description = "Every setting, as it now stands.", body = Options),
        (status = BAD_REQUEST, description = "A setting taverne does not know, or of the wrong type.", body = Failure),
    ),
)]
async fn change_settings(
    State(shared): State<Shared>,
    Json(changed): Json<Options>,
) -> Result<axum::Json<Map<String, Value>>, Error> {
    let changed = match serde_json::to_value(changed) {
        Ok(Value::Object(fields)) => fields,
        _ => Map::new(),
    };
    Settings::change::<_, Error>(shared.data(), |file| {
        let mut held = file
            .at(&AT)
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        held.extend(changed);
        file.set(&AT, Value::Object(held));
        Ok(())
    })?;
    Ok(axum::Json(summary::view(&shared.settings()?)))
}

/// The routes over the summary settings.
pub(super) fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new().routes(routes!(settings, change_settings))
}
