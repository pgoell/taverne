use axum::extract::State;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::{Code, Error, Failure, Json};
use crate::api::state::Shared;
use crate::prompt::injection::vectors::settings::view;

const AT: [&str; 2] = ["extension_settings", "vectors"];

/// The vector storage settings, under the names SillyTavern's
/// `extension_settings.vectors` gives them. An answer carries every one; a
/// change carries only the ones it changes.
#[derive(Debug, Default, Deserialize, Serialize, ToSchema)]
#[schema(as = vectors::Settings)]
#[serde(deny_unknown_fields)]
pub struct Vectors {
    /// Who embeds: `openrouter`, `openai` or `vllm`. SillyTavern's default,
    /// `transformers`, runs inside its own server, so taverne embeds nothing
    /// with it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub openrouter_model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub openai_model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vllm_model: Option<String>,
    /// The vLLM server's root, and OpenAI's when `use_alt_endpoint` is on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alt_endpoint_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub use_alt_endpoint: Option<bool>,
    /// How many of the newest messages a query is made of.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub query: Option<u64>,
    /// How close, from 0 to 1, a file chunk or an entry has to come.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub score_threshold: Option<f64>,
    /// A delimiter chunks are cut at before any other.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub force_chunk_delimiter: Option<String>,
    /// Chat memory: old messages brought back by meaning.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled_chats: Option<bool>,
    /// Whether hidden messages may be brought back too.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keep_hidden: Option<bool>,
    /// The text the messages go into, at `{{text}}`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    /// 0 below the main prompt, 2 above it, 1 in the chat at `depth`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub depth: Option<i64>,
    /// How many of the newest messages are never brought back.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub protect: Option<u64>,
    /// How many messages a turn brings back at most.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub insert: Option<u64>,
    /// How long a chunk of a message is, in characters, or 0 for whole.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_chunk_size: Option<u64>,
    /// The Data Bank: its files' chunks brought in by meaning.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled_files: Option<bool>,
    /// Whether chunks are cut at `force_chunk_delimiter` and nowhere else.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub only_custom_boundary: Option<bool>,
    /// A file this many kilobytes or smaller is one chunk.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size_threshold_db: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chunk_size_db: Option<u64>,
    /// How many chunks a turn brings in at most, over every file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chunk_count_db: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overlap_percent_db: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_template_db: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_position_db: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_depth_db: Option<i64>,
    /// 0 system, 1 user, 2 assistant.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_depth_role_db: Option<i64>,
    /// Lorebook entries marked vectorized, activated by meaning.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled_world_info: Option<bool>,
    /// Whether every entry is weighed, not only the marked ones.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled_for_all: Option<bool>,
    /// How many entries a turn activates at most.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_entries: Option<u64>,
}

fn shown(shared: &Shared) -> Result<axum::Json<Vectors>, Error> {
    let settings = shared.settings()?;
    let view = Value::Object(view(&settings));
    let shown = serde_json::from_value(view)
        .map_err(|error| Error::new(Code::Internal, error.to_string()))?;
    Ok(axum::Json(shown))
}

/// The vector storage settings, each at SillyTavern's default where
/// `settings.json` holds none.
#[utoipa::path(
    get,
    path = "/vectors/settings",
    tag = "vectors",
    responses((status = OK, description = "Every setting.", body = Vectors)),
)]
async fn show(State(shared): State<Shared>) -> Result<axum::Json<Vectors>, Error> {
    shown(&shared)
}

/// Changes the vector storage settings named, and leaves the rest.
///
/// They are kept in `settings.json` where SillyTavern keeps them, so both
/// read the same.
#[utoipa::path(
    put,
    path = "/vectors/settings",
    tag = "vectors",
    request_body = Vectors,
    responses(
        (status = OK, description = "Every setting, as it now stands.", body = Vectors),
        (status = BAD_REQUEST, description = "A setting taverne does not know, or of the wrong type.", body = Failure),
    ),
)]
async fn change(
    State(shared): State<Shared>,
    Json(changed): Json<Vectors>,
) -> Result<axum::Json<Vectors>, Error> {
    let changed = match serde_json::to_value(changed) {
        Ok(Value::Object(fields)) => fields,
        _ => Map::new(),
    };
    shared.change_settings(|settings| {
        let mut held = settings
            .at(&AT)
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        held.extend(changed);
        settings.set(&AT, Value::Object(held));
        Ok(())
    })?;
    shown(&shared)
}

/// The routes over the vector storage settings.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new().routes(routes!(show, change))
}
