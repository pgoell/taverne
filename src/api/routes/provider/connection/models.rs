use axum::extract::State;
use serde::Serialize;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::{Error, Failure};
use crate::api::state::Shared;
use crate::provider::backend::Model;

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
    /// What the model takes besides text: `image`, `video` or `audio`.
    pub inputs: Vec<String>,
}

impl Shown {
    fn of(model: Model) -> Self {
        Self {
            id: model.id,
            name: model.name,
            context_length: model.context_length,
            prompt_price: model.price.prompt,
            completion_price: model.price.completion,
            inputs: [
                ("image", model.inputs.image),
                ("video", model.inputs.video),
                ("audio", model.inputs.audio),
            ]
            .into_iter()
            .filter(|(_, takes)| *takes)
            .map(|(name, _)| name.to_owned())
            .collect(),
        }
    }
}

/// The models the connected provider offers, in the order it lists them.
///
/// The list comes from the provider on every request, because it changes
/// without taverne being told. A provider that fails or turns the request down
/// answers [`crate::api::error::Code::Upstream`], and a provider with no API
/// key yet, one set through `PUT /api/keys/{provider}` or in the server's
/// environment, answers [`crate::api::error::Code::BadRequest`] saying where
/// to set one: a key nobody has set is the user's to add, not a fault of the
/// server's.
#[utoipa::path(
    get,
    path = "/models",
    operation_id = "listModels",
    tag = "models",
    responses(
        (status = OK, description = "The models.", body = Listed),
        (status = BAD_REQUEST, description = "The provider has no API key yet.", body = Failure),
        (status = BAD_GATEWAY, description = "The provider failed.", body = Failure),
    ),
)]
async fn list(State(shared): State<Shared>) -> Result<axum::Json<Listed>, Error> {
    let found = shared.fetch_models().await?;
    Ok(axum::Json(Listed {
        models: found.into_iter().map(Shown::of).collect(),
    }))
}

/// The route over the model list.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new().routes(routes!(list))
}
