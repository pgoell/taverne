use axum::extract::State;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::{Code, Error, Failure, Json};
use crate::api::state::Shared;
use crate::provider::key::Source;
use crate::store::settings::secrets::OPENROUTER;

/// The label a key set here carries in SillyTavern's key list.
const LABEL: &str = "taverne";

/// Where the key in use comes from.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = keys::Origin)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    /// The `OPENROUTER_API_KEY` environment variable, which overrides the key
    /// set here.
    Environment,
    /// The key set here, kept in SillyTavern's `secrets.json`.
    Stored,
}

/// Whether a key is in use, never the key itself.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = keys::Shown)]
pub struct Shown {
    /// Where the key in use comes from, or nothing when there is none.
    pub origin: Option<Origin>,
    /// The key in use masked as SillyTavern shows it, `*******abc`, or nothing
    /// when there is none.
    pub hint: Option<String>,
}

/// A key to use from now on.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = keys::Given)]
pub struct Given {
    pub key: String,
}

fn shown(shared: &Shared) -> Result<axum::Json<Shown>, Error> {
    let found = shared.openrouter_key()?;
    Ok(axum::Json(Shown {
        hint: found.as_ref().map(|(key, _)| key.hint()),
        origin: found.map(|(_, source)| match source {
            Source::Environment => Origin::Environment,
            Source::Stored => Origin::Stored,
        }),
    }))
}

/// Whether there is an OpenRouter key, and where it comes from.
#[utoipa::path(
    get,
    path = "/keys/openrouter",
    operation_id = "showKey",
    tag = "keys",
    responses((status = OK, description = "The key in use, masked.", body = Shown)),
)]
async fn show(State(shared): State<Shared>) -> Result<axum::Json<Shown>, Error> {
    shown(&shared)
}

/// Sets the OpenRouter key.
///
/// The key goes into SillyTavern's `secrets.json` as its active OpenRouter
/// key, so SillyTavern uses it too, and no answer carries it back. An
/// `OPENROUTER_API_KEY` in the server's environment still overrides it.
#[utoipa::path(
    put,
    path = "/keys/openrouter",
    operation_id = "setKey",
    tag = "keys",
    request_body = Given,
    responses(
        (status = OK, description = "The key in use, masked.", body = Shown),
        (status = BAD_REQUEST, description = "The key is empty.", body = Failure),
    ),
)]
async fn set(
    State(shared): State<Shared>,
    Json(given): Json<Given>,
) -> Result<axum::Json<Shown>, Error> {
    let key = given.key.trim();
    if key.is_empty() {
        return Err(Error::new(Code::BadRequest, "the key is empty"));
    }
    let mut secrets = shared.secrets()?;
    secrets.add(OPENROUTER, key, LABEL);
    secrets.save(shared.data())?;
    shown(&shared)
}

/// Takes the active OpenRouter key out of `secrets.json`.
///
/// As in SillyTavern, the next key it keeps for OpenRouter becomes active, so
/// the answer says which key is in use now, if any.
#[utoipa::path(
    delete,
    path = "/keys/openrouter",
    operation_id = "clearKey",
    tag = "keys",
    responses((status = OK, description = "The key in use now, masked.", body = Shown)),
)]
async fn clear(State(shared): State<Shared>) -> Result<axum::Json<Shown>, Error> {
    let mut secrets = shared.secrets()?;
    if secrets.remove_active(OPENROUTER) {
        secrets.save(shared.data())?;
    }
    shown(&shared)
}

/// The routes over the provider API key.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new().routes(routes!(show, set, clear))
}
