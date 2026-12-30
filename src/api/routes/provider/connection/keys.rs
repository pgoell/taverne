use axum::extract::{Path, State};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::{Code, Error, Failure, Json};
use crate::api::state::Shared;
use crate::provider::key::Source;
use crate::store::settings::secrets::{Secrets, Service};

/// The label a key set here carries in SillyTavern's key list when the
/// request names none.
const LABEL: &str = "taverne";

/// Where the key in use comes from.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = keys::Origin)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    /// The provider's environment variable, `OPENROUTER_API_KEY` or
    /// `OPENAI_API_KEY`, which overrides the keys set here.
    Environment,
    /// The active key set here, kept in SillyTavern's `secrets.json`.
    Stored,
}

/// One key `secrets.json` keeps for the provider, masked.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = keys::Listed)]
pub struct Listed {
    /// The id to pick or remove the key by.
    pub id: String,
    pub label: String,
    /// The key masked as SillyTavern shows it, `*******abc`.
    pub hint: String,
    /// Whether this is the stored key in use.
    pub active: bool,
}

/// Which key is in use and which keys are kept, never a key itself.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = keys::Shown)]
pub struct Shown {
    /// Where the key in use comes from, or nothing when there is none.
    pub origin: Option<Origin>,
    /// The key in use masked as SillyTavern shows it, `*******abc`, or nothing
    /// when there is none.
    pub hint: Option<String>,
    /// Every key `secrets.json` keeps for the provider, in its order.
    pub keys: Vec<Listed>,
}

/// The keys of one provider.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = keys::Provider)]
pub struct Provider {
    /// The provider, as SillyTavern names it: `openrouter`, `claude` ...
    pub provider: String,
    #[serde(flatten)]
    pub shown: Shown,
}

/// A key to use from now on.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = keys::Given)]
pub struct Given {
    pub key: String,
    /// The name SillyTavern's key list shows it by, `taverne` when left out.
    #[serde(default)]
    pub label: Option<String>,
}

fn service(slug: &str) -> Result<Service, Error> {
    Service::from_slug(slug).ok_or_else(|| {
        Error::new(
            Code::NotFound,
            format!("taverne keeps no keys for a provider {slug:?}"),
        )
    })
}

fn shown_of(shared: &Shared, secrets: &Secrets, service: Service) -> Shown {
    let entries = secrets.list(&service.name());
    let found = shared.pick_service(service, secrets.active(&service.name()));
    Shown {
        hint: found.as_ref().map(|(key, _)| key.hint()),
        origin: found.map(|(_, source)| match source {
            Source::Environment => Origin::Environment,
            Source::Stored => Origin::Stored,
        }),
        keys: entries
            .into_iter()
            .map(|entry| Listed {
                hint: entry.key.hint(),
                id: entry.id,
                label: entry.label,
                active: entry.active,
            })
            .collect(),
    }
}

pub(super) fn shown(shared: &Shared, service: Service) -> Result<axum::Json<Shown>, Error> {
    Ok(axum::Json(shown_of(shared, &shared.secrets()?, service)))
}

/// Every provider taverne keeps keys for, with the keys of each, masked.
#[utoipa::path(
    get,
    path = "/keys",
    tag = "keys",
    operation_id = "listKeys",
    responses((status = OK, description = "Each provider's keys, masked.", body = [Provider])),
)]
async fn list(State(shared): State<Shared>) -> Result<axum::Json<Vec<Provider>>, Error> {
    let secrets = shared.secrets()?;
    Ok(axum::Json(
        Service::ALL
            .into_iter()
            .map(|service| Provider {
                provider: service.slug().to_owned(),
                shown: shown_of(&shared, &secrets, service),
            })
            .collect(),
    ))
}

/// Whether there is a key for the provider, where it comes from, and the keys
/// kept for it.
#[utoipa::path(
    get,
    path = "/keys/{provider}",
    tag = "keys",
    operation_id = "showKeys",
    params(("provider" = String, Path, description = "The provider as SillyTavern names it: `openrouter`, `openai`, `claude`, `makersuite`, `mistralai`, `cohere`, `perplexity`, `groq`, `deepseek`, `xai`, `subq`, `custom`, `vllm`, `novel` or `horde`.")),
    responses(
        (status = OK, description = "The keys, masked.", body = Shown),
        (status = NOT_FOUND, description = "No such provider.", body = Failure),
    ),
)]
async fn show(
    State(shared): State<Shared>,
    Path(provider): Path<String>,
) -> Result<axum::Json<Shown>, Error> {
    shown(&shared, service(&provider)?)
}

/// Adds a key for the provider and makes it the one in use.
///
/// The key goes into SillyTavern's `secrets.json` as the provider's active
/// key, beside the ones kept before, so SillyTavern uses it too, and no answer
/// carries it back. The provider's environment variable still overrides it.
#[utoipa::path(
    put,
    path = "/keys/{provider}",
    tag = "keys",
    operation_id = "addKey",
    params(("provider" = String, Path, description = "The provider as SillyTavern names it.")),
    request_body = Given,
    responses(
        (status = OK, description = "The keys, masked.", body = Shown),
        (status = BAD_REQUEST, description = "The key is empty.", body = Failure),
        (status = NOT_FOUND, description = "No such provider.", body = Failure),
    ),
)]
async fn set(
    State(shared): State<Shared>,
    Path(provider): Path<String>,
    Json(given): Json<Given>,
) -> Result<axum::Json<Shown>, Error> {
    let service = service(&provider)?;
    let key = given.key.trim();
    if key.is_empty() {
        return Err(Error::new(Code::BadRequest, "the key is empty"));
    }
    let label = given
        .label
        .as_deref()
        .map(str::trim)
        .filter(|label| !label.is_empty())
        .unwrap_or(LABEL);
    Secrets::change::<_, Error>(shared.data(), |secrets| {
        secrets.add(&service.name(), key, label);
        Ok(())
    })?;
    shown(&shared, service)
}

/// Takes the provider's active key out of `secrets.json`.
///
/// As in SillyTavern, the next key it keeps for the provider becomes active,
/// so the answer says which key is in use now, if any.
#[utoipa::path(
    delete,
    path = "/keys/{provider}",
    tag = "keys",
    operation_id = "clearKey",
    params(("provider" = String, Path, description = "The provider as SillyTavern names it.")),
    responses(
        (status = OK, description = "The keys left, masked.", body = Shown),
        (status = NOT_FOUND, description = "No such provider.", body = Failure),
    ),
)]
async fn clear(
    State(shared): State<Shared>,
    Path(provider): Path<String>,
) -> Result<axum::Json<Shown>, Error> {
    let service = service(&provider)?;
    Secrets::change::<_, Error>(shared.data(), |secrets| {
        secrets.remove_active(&service.name());
        Ok(())
    })?;
    shown(&shared, service)
}

/// Makes a key kept for the provider the one in use.
#[utoipa::path(
    put,
    path = "/keys/{provider}/{id}/active",
    tag = "keys",
    operation_id = "pickKey",
    params(
        ("provider" = String, Path, description = "The provider as SillyTavern names it."),
        ("id" = String, Path, description = "The key's id, from the list."),
    ),
    responses(
        (status = OK, description = "The keys, masked.", body = Shown),
        (status = NOT_FOUND, description = "No such provider or key.", body = Failure),
    ),
)]
async fn pick(
    State(shared): State<Shared>,
    Path((provider, id)): Path<(String, String)>,
) -> Result<axum::Json<Shown>, Error> {
    let service = service(&provider)?;
    Secrets::change(shared.data(), |secrets| {
        if secrets.select(&service.name(), &id) {
            Ok(())
        } else {
            Err(no_key(&id))
        }
    })?;
    shown(&shared, service)
}

/// Takes one key kept for the provider out of `secrets.json`. When it was the
/// one in use, the first key left takes its place.
#[utoipa::path(
    delete,
    path = "/keys/{provider}/{id}",
    tag = "keys",
    operation_id = "removeKey",
    params(
        ("provider" = String, Path, description = "The provider as SillyTavern names it."),
        ("id" = String, Path, description = "The key's id, from the list."),
    ),
    responses(
        (status = OK, description = "The keys left, masked.", body = Shown),
        (status = NOT_FOUND, description = "No such provider or key.", body = Failure),
    ),
)]
async fn remove(
    State(shared): State<Shared>,
    Path((provider, id)): Path<(String, String)>,
) -> Result<axum::Json<Shown>, Error> {
    let service = service(&provider)?;
    Secrets::change(shared.data(), |secrets| {
        if secrets.remove(&service.name(), &id) {
            Ok(())
        } else {
            Err(no_key(&id))
        }
    })?;
    shown(&shared, service)
}

fn no_key(id: &str) -> Error {
    Error::new(Code::NotFound, format!("no key {id:?}"))
}

/// The routes over the provider API keys.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(list))
        .routes(routes!(show, set, clear))
        .routes(routes!(remove))
        .routes(routes!(pick))
}
