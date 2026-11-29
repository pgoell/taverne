use axum::extract::State;
use serde::Serialize;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::{Error, Failure};
use crate::api::state::Shared;
use crate::provider::backend::{Backend, Model};
use crate::provider::error::ProviderError;
use crate::provider::openrouter::client::{Client, KEY_VAR};

/// The models a chat can be sent to.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = models::Listed)]
pub struct Listed {
    pub models: Vec<Shown>,
}

/// One model: what to name it in a request, what to show a person, and what it
/// costs.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = models::Shown)]
pub struct Shown {
    /// The id a request names the model by.
    pub id: String,
    pub name: String,
    /// How many tokens of prompt and reply together the model takes, 0 when
    /// the provider does not say.
    pub context_length: u32,
    /// US dollars per prompt token.
    pub prompt_price: f64,
    /// US dollars per reply token.
    pub completion_price: f64,
}

impl Shown {
    fn of(model: Model) -> Self {
        Self {
            id: model.id,
            name: model.name,
            context_length: model.context_length,
            prompt_price: model.price.prompt,
            completion_price: model.price.completion,
        }
    }
}

/// The models OpenRouter offers, in the order it lists them.
///
/// The list comes from the provider on every request, because it changes
/// without taverne being told. A provider that fails or turns the request down
/// answers [`crate::api::error::Code::Upstream`], and a server with no API key,
/// set through `PUT /api/keys/openrouter` or in its environment, answers
/// [`crate::api::error::Code::Internal`] saying where to set one.
#[utoipa::path(
    get,
    path = "/models",
    operation_id = "listModels",
    tag = "models",
    responses(
        (status = OK, description = "The models.", body = Listed),
        (status = BAD_GATEWAY, description = "The provider failed.", body = Failure),
    ),
)]
async fn list(State(shared): State<Shared>) -> Result<axum::Json<Listed>, Error> {
    let (key, _) = shared
        .openrouter_key()?
        .ok_or_else(|| ProviderError::NoKey {
            var: KEY_VAR.to_owned(),
        })?;
    let client = Client::new(key, shared.models());
    let found = client.models().await?;
    Ok(axum::Json(Listed {
        models: found.into_iter().map(Shown::of).collect(),
    }))
}

/// The route over the model list.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new().routes(routes!(list))
}
