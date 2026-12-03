use axum::extract::State;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::{Code, Error, Failure, Json};
use crate::api::state::Shared;
use crate::store::data_dir::Kind as Folder;
use crate::store::presets::folder::Folder as Presets;
use crate::store::settings::file::Settings;
use crate::store::settings::profiles::source::{CHAT, Source, chosen, model_key};
use crate::store::settings::secrets::Service;

/// The chat completion provider replies come from, and the model kept for it.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = connection::Shown)]
pub struct Shown {
    /// The provider, as SillyTavern's `chat_completion_source` names it:
    /// `openrouter`, `claude`, `makersuite` ...
    pub provider: String,
    /// The model replies ask the provider for: the one the settings keep for
    /// it, else the selected preset's, and none when neither names one.
    pub model: Option<String>,
    /// A custom server's URL, for the `custom` provider.
    pub url: Option<String>,
    /// Every provider replies can come from, in the order to offer them.
    pub providers: Vec<Offered>,
}

/// A provider replies can come from.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = connection::Offered)]
pub struct Offered {
    /// The name requests and keys go by.
    pub id: String,
    /// The name to show a person.
    pub name: String,
}

/// The provider to send replies to from now on.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = connection::Chosen)]
pub struct Chosen {
    pub provider: String,
    /// The model to keep for it. Left out, the model it kept before stays.
    #[serde(default)]
    pub model: Option<String>,
    /// A custom server's URL. Left out, the URL kept before stays.
    #[serde(default)]
    pub url: Option<String>,
}

fn display(service: Service) -> &'static str {
    match service {
        Service::OpenRouter => "OpenRouter",
        Service::OpenAi => "OpenAI",
        Service::Claude => "Claude",
        Service::MakerSuite => "Google AI Studio",
        Service::MistralAi => "Mistral AI",
        Service::Cohere => "Cohere",
        Service::Perplexity => "Perplexity",
        Service::Groq => "Groq",
        Service::DeepSeek => "DeepSeek",
        Service::XAi => "xAI",
        Service::SubQ => "SubQ",
        Service::Custom => "Custom (OpenAI-compatible)",
        Service::Vllm => "vLLM",
        Service::NovelAi => "NovelAI",
        Service::Horde => "AI Horde",
    }
}

/// The model a reply would ask the source for, as a turn resolves it: the
/// model the settings keep for the source, else the one the selected chat
/// completion preset keeps for it.
fn model_in_force(shared: &Shared, settings: &Settings, source: &Source) -> Option<String> {
    if source.model.is_some() {
        return source.model.clone();
    }
    let fields = Presets::new(shared.data(), Folder::OpenAiSettings)
        .read(settings.preset()?)
        .ok()?;
    fields
        .get(&model_key(source.service.slug()))?
        .as_str()
        .filter(|model| chosen(model))
        .map(str::to_owned)
}

fn shown(shared: &Shared, settings: &Settings, source: Source) -> Shown {
    Shown {
        provider: source.service.slug().to_owned(),
        model: model_in_force(shared, settings, &source),
        url: source.url,
        providers: CHAT
            .iter()
            .map(|service| Offered {
                id: service.slug().to_owned(),
                name: display(*service).to_owned(),
            })
            .collect(),
    }
}

fn unknown(slug: String) -> Error {
    Error::new(
        Code::BadRequest,
        format!(
            "taverne cannot send to the chat completion source {slug:?}: pick another provider"
        ),
    )
}

/// The provider replies come from.
#[utoipa::path(
    get,
    path = "/connection",
    operation_id = "readConnection",
    tag = "connection",
    responses(
        (status = OK, description = "The connection.", body = Shown),
        (status = BAD_REQUEST, description = "The settings name a source taverne does not send to.", body = Failure),
    ),
)]
async fn read(State(shared): State<Shared>) -> Result<axum::Json<Shown>, Error> {
    let settings = Settings::read_or_new(shared.data())?;
    let source = Source::read(&settings).map_err(unknown)?;
    Ok(axum::Json(shown(&shared, &settings, source)))
}

/// Sends replies to another provider, as SillyTavern's API picker does: the
/// settings' `chat_completion_source` and the model kept for it.
#[utoipa::path(
    put,
    path = "/connection",
    operation_id = "chooseConnection",
    tag = "connection",
    request_body = Chosen,
    responses(
        (status = OK, description = "The connection as kept.", body = Shown),
        (status = BAD_REQUEST, description = "No such chat completion provider.", body = Failure),
    ),
)]
async fn choose(
    State(shared): State<Shared>,
    Json(chosen): Json<Chosen>,
) -> Result<axum::Json<Shown>, Error> {
    let service = Service::from_slug(&chosen.provider)
        .filter(|service| CHAT.contains(service))
        .ok_or_else(|| unknown(chosen.provider.clone()))?;
    let kept = Settings::change::<_, Error>(shared.data(), |settings| {
        Source {
            service,
            model: chosen.model.filter(|model| !model.is_empty()),
            url: chosen.url,
        }
        .save(settings);
        let source = Source::read(settings).map_err(unknown)?;
        Ok(shown(&shared, settings, source))
    })?;
    Ok(axum::Json(kept))
}

/// The route over the connection.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new().routes(routes!(read, choose))
}
