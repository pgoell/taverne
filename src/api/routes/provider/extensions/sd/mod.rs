//! The image generation routes: the settings under `extension_settings.sd`,
//! the OpenRouter models that answer with pictures, and drawing one into a
//! chat.

/// The macros of a finished picture prompt.
mod macros;
/// Drawing a picture into a chat.
pub(crate) mod picture;
/// What a picture is of, before the prefixes go round it.
mod subject;

use axum::extract::State;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::{Error, Failure, Json};
use crate::api::state::Shared;
use crate::extensions::sd::settings::{AT, view};
use crate::provider::chat::openrouter::client::KEY_VAR;
use crate::provider::chat::openrouter::images::Images;
use crate::provider::error::ProviderError;
use crate::store::settings::file::Settings;
use crate::store::settings::secrets::Service;

/// The image generation settings, under the names SillyTavern's
/// `extension_settings.sd` gives them. An answer carries every one taverne
/// reads; a change carries only the ones it changes, and every other key of
/// the file, the backends out of scope among them, is left where it is.
#[derive(Debug, Default, Deserialize, Serialize, ToSchema)]
#[schema(as = sd::Settings)]
#[serde(deny_unknown_fields)]
pub struct Sd {
    /// The OpenRouter model that draws, one of `GET /api/images/models`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The width the aspect ratio is worked out from. OpenRouter takes a
    /// ratio rather than a size, so the pixels themselves are the model's to
    /// choose.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    /// What goes before every prompt. `{prompt}` in it is where the prompt
    /// goes instead of after it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt_prefix: Option<String>,
    /// What to keep out of every picture. OpenRouter's image generation takes
    /// no negative prompt, so it is kept beside the picture rather than sent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub negative_prompt: Option<String>,
    /// Whether the model's prompt is left as it wrote it, bar the whitespace,
    /// rather than cut down to a comma-separated list.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minimal_prompt_processing: Option<bool>,
    /// Whether the size is snapped to one the model knows. Kept for
    /// SillyTavern's sake; OpenRouter is sent a ratio, so it changes nothing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snap: Option<bool>,
    /// Whether a message that asks for a picture draws one by itself. taverne
    /// does not read messages for that, so it is kept for SillyTavern's sake.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interactive_mode: Option<bool>,
    /// Whether a picture drawn from the composer menu is shown in the chat
    /// rather than hidden from the prompt.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wand_visible: Option<bool>,
    /// The same for one drawn with `/sd`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command_visible: Option<bool>,
    /// The instruction each mode asks the model with, by the number
    /// SillyTavern's `generationMode` gives the mode, and `-1` for the text of
    /// the message a picture goes into.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<Object>)]
    pub prompts: Option<Map<String, Value>>,
    /// What goes before the prompt for one character, by card file name.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<Object>)]
    pub character_prompts: Option<Map<String, Value>>,
    /// What to keep out of one character's pictures, by card file name.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<Object>)]
    pub character_negative_prompts: Option<Map<String, Value>>,
}

/// The models that draw pictures.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = sd::DrawingModels)]
pub struct DrawingModels {
    pub models: Vec<Drawing>,
}

/// One model that answers with pictures.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = sd::Drawing)]
pub struct Drawing {
    /// The id a request names the model by.
    pub id: String,
    pub name: String,
}

fn shown(shared: &Shared) -> Result<axum::Json<Map<String, Value>>, Error> {
    Ok(axum::Json(view(&shared.settings()?)))
}

/// The image generation settings, each at SillyTavern's default where
/// `settings.json` holds none.
#[utoipa::path(
    get,
    path = "/images/settings",
    operation_id = "showImageSettings",
    tag = "images",
    responses((status = OK, description = "Every setting.", body = Sd)),
)]
async fn show(State(shared): State<Shared>) -> Result<axum::Json<Map<String, Value>>, Error> {
    shown(&shared)
}

/// Changes the image generation settings named, and leaves the rest.
///
/// They are kept in `settings.json` where SillyTavern keeps them, so both
/// read the same. The maps in it (`prompts`, `character_prompts`,
/// `character_negative_prompts`) merge entry by entry: an entry left out is
/// kept, and one set to `""` is emptied.
#[utoipa::path(
    put,
    path = "/images/settings",
    operation_id = "changeImageSettings",
    tag = "images",
    request_body = Sd,
    responses(
        (status = OK, description = "Every setting, as it now stands.", body = Sd),
        (status = BAD_REQUEST, description = "A setting taverne does not know, or of the wrong type.", body = Failure),
    ),
)]
async fn change(
    State(shared): State<Shared>,
    Json(changed): Json<Sd>,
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

/// The OpenRouter models that answer with pictures, by id.
///
/// The list comes from the provider on every request, because it changes
/// without taverne being told. A server with no OpenRouter key answers
/// [`crate::api::error::Code::BadRequest`] saying where to set one.
#[utoipa::path(
    get,
    path = "/images/models",
    operation_id = "listImageModels",
    tag = "images",
    responses(
        (status = OK, description = "The models.", body = DrawingModels),
        (status = BAD_REQUEST, description = "No OpenRouter key is set yet.", body = Failure),
        (status = BAD_GATEWAY, description = "The provider failed.", body = Failure),
    ),
)]
async fn models(State(shared): State<Shared>) -> Result<axum::Json<DrawingModels>, Error> {
    let (key, _) = shared
        .key(Service::OpenRouter)?
        .ok_or_else(|| ProviderError::NoKey {
            var: KEY_VAR.to_owned(),
        })?;
    let found = Images::new(key, shared.models())
        .with_policy(shared.outbound_policy())
        .models()
        .await?;
    Ok(axum::Json(DrawingModels {
        models: found
            .into_iter()
            .map(|model| Drawing {
                id: model.id,
                name: model.name,
            })
            .collect(),
    }))
}

/// The routes over image generation.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(show, change))
        .routes(routes!(models))
        .merge(picture::routes())
}
