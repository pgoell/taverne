use axum::extract::{Path, State};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::{Code, Error, Failure, Json};
use crate::api::state::Shared;
use crate::extensions::translate::backend::{DEEPL_KEY, LIBRE_KEY, LIBRE_URL};
use crate::provider::key::Key;
use crate::store::settings::secrets::Secrets;

/// The label a value set here carries in SillyTavern's key list.
const LABEL: &str = "taverne";

const SECRET: &str = "`deepl`, `libre` or `libre_url`.";

/// What the backends are reached with, each key masked as SillyTavern shows
/// it, never a key itself.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = translate::Keys)]
pub struct Keys {
    /// The DeepL key, masked, or nothing when there is none.
    pub deepl: Option<String>,
    /// The LibreTranslate key, masked, or nothing when the server asks for
    /// none.
    pub libre: Option<String>,
    /// The LibreTranslate server's URL, which is no secret and shows whole.
    pub libre_url: Option<String>,
}

/// A value to keep in `secrets.json` from now on.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = translate::Given)]
pub struct Given {
    pub value: String,
}

/// One of the three names `secrets.json` holds for translation, as
/// SillyTavern's `SECRET_KEYS` names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Secret {
    Deepl,
    Libre,
    LibreUrl,
}

impl Secret {
    const ALL: [Self; 3] = [Self::Deepl, Self::Libre, Self::LibreUrl];

    fn name(self) -> &'static str {
        match self {
            Self::Deepl => DEEPL_KEY,
            Self::Libre => LIBRE_KEY,
            Self::LibreUrl => LIBRE_URL,
        }
    }

    /// Whether an answer masks the value. A URL is no secret, so it shows
    /// whole and the user can see which server they set.
    fn masked(self) -> bool {
        self != Self::LibreUrl
    }

    fn of(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|secret| secret.name() == name)
    }
}

fn named(secret: &str) -> Result<Secret, Error> {
    Secret::of(secret).ok_or_else(|| {
        Error::new(
            Code::NotFound,
            format!("translation keeps no secret {secret:?}"),
        )
    })
}

fn shown(shared: &Shared) -> Result<axum::Json<Keys>, Error> {
    let secrets = shared.secrets()?;
    let held = |secret: Secret| {
        secrets.active(secret.name()).map(|value| {
            if secret.masked() {
                Key::new(value).hint()
            } else {
                value.to_owned()
            }
        })
    };
    Ok(axum::Json(Keys {
        deepl: held(Secret::Deepl),
        libre: held(Secret::Libre),
        libre_url: held(Secret::LibreUrl),
    }))
}

/// Whether the DeepL and LibreTranslate keys are set, and which
/// LibreTranslate server is used.
#[utoipa::path(
    get,
    path = "/translate/keys",
    operation_id = "showTranslateKeys",
    tag = "translate",
    responses((status = OK, description = "The keys, masked.", body = Keys)),
)]
async fn show(State(shared): State<Shared>) -> Result<axum::Json<Keys>, Error> {
    shown(&shared)
}

/// Keeps a translation key, or the LibreTranslate URL, in `secrets.json`.
///
/// It goes in under SillyTavern's own secret name, as the active entry beside
/// the ones kept before, so SillyTavern reads it too, and no answer carries it
/// back.
#[utoipa::path(
    put,
    path = "/translate/keys/{secret}",
    operation_id = "setTranslateKey",
    tag = "translate",
    params(("secret" = String, Path, description = SECRET)),
    request_body = Given,
    responses(
        (status = OK, description = "The keys, masked.", body = Keys),
        (status = BAD_REQUEST, description = "The value is empty.", body = Failure),
        (status = NOT_FOUND, description = "No such secret.", body = Failure),
    ),
)]
async fn set(
    State(shared): State<Shared>,
    Path(secret): Path<String>,
    Json(given): Json<Given>,
) -> Result<axum::Json<Keys>, Error> {
    let secret = named(&secret)?;
    let value = given.value.trim();
    if value.is_empty() {
        return Err(Error::new(Code::BadRequest, "the value is empty"));
    }
    Secrets::change::<_, Error>(shared.data(), |secrets| {
        secrets.add(secret.name(), value, LABEL);
        Ok(())
    })?;
    shown(&shared)
}

/// Takes a translation key, or the LibreTranslate URL, out of `secrets.json`.
#[utoipa::path(
    delete,
    path = "/translate/keys/{secret}",
    operation_id = "clearTranslateKey",
    tag = "translate",
    params(("secret" = String, Path, description = SECRET)),
    responses(
        (status = OK, description = "The keys left, masked.", body = Keys),
        (status = NOT_FOUND, description = "No such secret.", body = Failure),
    ),
)]
async fn clear(
    State(shared): State<Shared>,
    Path(secret): Path<String>,
) -> Result<axum::Json<Keys>, Error> {
    let secret = named(&secret)?;
    Secrets::change::<_, Error>(shared.data(), |secrets| {
        secrets.remove_active(secret.name());
        Ok(())
    })?;
    shown(&shared)
}

/// The routes over what the translation backends are reached with.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(show))
        .routes(routes!(set, clear))
}
