use axum::extract::State;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::{Error, Failure, Json};
use crate::api::routes::chats::reply::{CACHING_PATH, read_caching, read_stabilize_prefix};
use crate::api::state::Shared;
use crate::provider::backend::Lifetime;
use crate::store::settings::file::Settings;

/// Prompt caching settings kept under `extension_settings.taverne.caching`.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = caching::Settings)]
pub struct Shown {
    /// How many role changes from the end of history to place a breakpoint, or
    /// `-1` to disable the history breakpoint.
    #[serde(rename = "cachingAtDepth")]
    pub caching_at_depth: i64,
    /// Whether the system prompt block carries a cache breakpoint.
    #[serde(rename = "enableSystemPromptCache")]
    pub enable_system_prompt_cache: bool,
    /// Whether to ask for an extended one-hour cache TTL where supported.
    #[serde(rename = "extendedTTL")]
    pub extended_ttl: bool,
    /// Whether to keep the cached prompt prefix stable across turns by
    /// moving dynamic lorebook entries and depth injections to the uncached
    /// tail, pinning pre-history macros for the cache TTL, and capping
    /// reasoning and prompt regex depth windows.
    #[serde(rename = "stabilizePrefix")]
    pub stabilize_prefix: bool,
}

/// Partial update for prompt caching settings.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[schema(as = caching::Change)]
#[serde(deny_unknown_fields)]
pub struct Change {
    #[serde(rename = "cachingAtDepth", default)]
    pub caching_at_depth: Option<i64>,
    #[serde(rename = "enableSystemPromptCache", default)]
    pub enable_system_prompt_cache: Option<bool>,
    #[serde(rename = "extendedTTL", default)]
    pub extended_ttl: Option<bool>,
    #[serde(rename = "stabilizePrefix", default)]
    pub stabilize_prefix: Option<bool>,
}

fn shown(settings: &Settings) -> Shown {
    let held = read_caching(settings);
    Shown {
        caching_at_depth: held
            .at_depth
            .and_then(|d| i64::try_from(d).ok())
            .unwrap_or(-1),
        enable_system_prompt_cache: held.system_prompt,
        extended_ttl: held.lifetime == Lifetime::OneHour,
        stabilize_prefix: read_stabilize_prefix(settings),
    }
}

/// Reads prompt caching settings with defaults filled in.
#[utoipa::path(
    get,
    path = "/caching/settings",
    operation_id = "showCachingSettings",
    tag = "settings",
    responses((status = OK, description = "Prompt caching settings.", body = Shown)),
)]
async fn show(State(shared): State<Shared>) -> Result<axum::Json<Shown>, Error> {
    Ok(axum::Json(shown(&shared.settings()?)))
}

/// Updates prompt caching settings under `extension_settings.taverne.caching`.
#[utoipa::path(
    put,
    path = "/caching/settings",
    operation_id = "changeCachingSettings",
    tag = "settings",
    request_body = Change,
    responses(
        (status = OK, description = "Updated prompt caching settings.", body = Shown),
        (status = BAD_REQUEST, description = "Unknown setting or invalid value.", body = Failure),
    ),
)]
async fn change(
    State(shared): State<Shared>,
    Json(patch): Json<Change>,
) -> Result<axum::Json<Shown>, Error> {
    Settings::change::<_, Error>(shared.data(), |settings| {
        let mut held = settings
            .at(&CACHING_PATH)
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        apply(&mut held, &patch);
        settings.set(&CACHING_PATH, Value::Object(held));
        Ok(())
    })?;
    Ok(axum::Json(shown(&shared.settings()?)))
}

fn apply(held: &mut Map<String, Value>, patch: &Change) {
    if let Some(depth) = patch.caching_at_depth {
        held.insert("cachingAtDepth".to_owned(), depth.into());
    }
    if let Some(system) = patch.enable_system_prompt_cache {
        held.insert("enableSystemPromptCache".to_owned(), system.into());
    }
    if let Some(ttl) = patch.extended_ttl {
        held.insert("extendedTTL".to_owned(), ttl.into());
    }
    if let Some(stabilize) = patch.stabilize_prefix {
        held.insert("stabilizePrefix".to_owned(), stabilize.into());
    }
}

/// Routes for prompt caching settings.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new().routes(routes!(show, change))
}
