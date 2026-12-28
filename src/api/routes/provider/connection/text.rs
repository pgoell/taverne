//! The text completion connection: whether replies come from a server of the
//! user's own rather than a chat completion provider, which server, the
//! templates and system prompt its one-string prompt is built from, and the
//! samplers it is asked with, which is what SillyTavern's API connections
//! panel and its Advanced Formatting panel set.

use axum::extract::{Path, State};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::{Code, Error, Failure, Json};
use crate::api::routes::provider::connection::chosen::Offered;
use crate::api::state::Shared;
use crate::provider::text::client::Endpoint;
use crate::store::data_dir::{DataDir, Kind};
use crate::store::presets::folder::Folder;
use crate::store::presets::text_completion::TextCompletion;
use crate::store::settings::file::Settings;
use crate::store::settings::profiles::connection::{Skipped, load};
use crate::store::settings::profiles::profile::Mode;
use crate::store::settings::profiles::target::{Target, text_model_key};

const TEXTGEN: &str = "textgenerationwebui_settings";
const POWER_USER: &str = "power_user";

/// The sampler preset the settings select, as a connection profile reads it.
const PRESET: [&str; 2] = [TEXTGEN, "preset"];

/// The server type a folder that names none connects to, which is the type a
/// turn falls back to.
const DEFAULT_KIND: &str = "ooba";

/// The text completion connection, as `textgenerationwebui_settings` and
/// `power_user` hold it.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = text::Shown)]
pub struct Shown {
    /// Whether replies come from this server rather than a chat completion
    /// provider, which is what `main_api` selects.
    pub selected: bool,
    /// The server type, as SillyTavern's `type` names it: `llamacpp`,
    /// `koboldcpp`, `ooba` ...
    pub kind: String,
    /// The server's address, if the settings keep one for this type.
    pub url: Option<String>,
    /// The model to ask for, for a server that serves more than the one it
    /// loaded.
    pub model: Option<String>,
    /// Every server type taverne can ask, in the order to offer them. A
    /// folder may name one that is not here, which taverne cannot ask yet.
    pub kinds: Vec<Offered>,
    /// Whether the prompt is laid out in the instruct template's format:
    /// `power_user.instruct.enabled`.
    pub instruct_on: bool,
    /// The instruct template, which wraps each message.
    pub instruct: Picked,
    /// The context template, whose story string carries the character.
    pub context: Picked,
    /// Whether the system prompt opens the prompt:
    /// `power_user.sysprompt.enabled`.
    pub sysprompt_on: bool,
    /// The system prompt, which tells the model what the chat is.
    pub sysprompt: Picked,
    /// The sampler preset, which `textgenerationwebui_settings` holds the
    /// settings of.
    pub preset: Picked,
}

/// What a folder of templates or presets has selected, and every name it
/// holds.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = text::Picked)]
pub struct Picked {
    /// The name the settings select, whether or not a file of that name is
    /// still in the folder.
    pub name: Option<String>,
    pub names: Vec<String>,
}

/// What to change about the text completion connection. A field left out
/// stays as it was.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = text::Chosen)]
pub struct Chosen {
    /// `true` to send replies to this server from now on, `false` to send
    /// them to the chat completion provider instead.
    #[serde(default)]
    pub selected: Option<bool>,
    #[serde(default)]
    pub kind: Option<String>,
    /// The address of the server type in force once this change is made.
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub instruct_on: Option<bool>,
    /// The instruct template to put in place, by name. Whether instruct mode
    /// is on is `instruct_on`'s to say, as it is two controls in SillyTavern.
    #[serde(default)]
    pub instruct: Option<String>,
    #[serde(default)]
    pub context: Option<String>,
    #[serde(default)]
    pub sysprompt_on: Option<bool>,
    /// The system prompt to put in place, by name. Whether it is on is
    /// `sysprompt_on`'s to say, as it is two controls in SillyTavern.
    #[serde(default)]
    pub sysprompt: Option<String>,
    /// The sampler preset to select, by name: its settings land in
    /// `textgenerationwebui_settings`, so the next reply is asked with them.
    #[serde(default)]
    pub preset: Option<String>,
}

fn display(endpoint: Endpoint) -> &'static str {
    match endpoint {
        Endpoint::OpenRouter => "OpenRouter",
        Endpoint::LlamaCpp => "llama.cpp",
        Endpoint::Vllm => "vLLM",
        Endpoint::Tabby => "TabbyAPI",
        Endpoint::Ooba => "Text Generation WebUI (oobabooga)",
        Endpoint::KoboldCpp => "KoboldCpp",
        Endpoint::Generic => "Generic (OpenAI-compatible)",
    }
}

fn text(settings: &Settings, path: &[&str]) -> Option<String> {
    settings
        .at(path)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|found| !found.is_empty())
        .map(str::to_owned)
}

/// The server type the settings name, which is `ooba` while they name none,
/// as a turn reads it.
fn kind_of(settings: &Settings) -> String {
    text(settings, &[TEXTGEN, "type"]).unwrap_or_else(|| DEFAULT_KIND.to_owned())
}

fn template(data: &DataDir, settings: &Settings, kind: Kind, key: &str) -> Picked {
    Picked {
        name: text(settings, &[POWER_USER, key, "name"]),
        names: Folder::new(data, kind).names().unwrap_or_default(),
    }
}

/// Whether a setting under `power_user` is on, which is off while the folder
/// says nothing, as the prompt builder reads it.
fn enabled(settings: &Settings, key: &str) -> bool {
    settings
        .at(&[POWER_USER, key, "enabled"])
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// Whether replies come from a text completion server, by the `main_api` a
/// turn asks one for. A folder that names none sends to a chat completion
/// provider.
fn selected(settings: &Settings) -> bool {
    settings.at(&["main_api"]).and_then(Value::as_str) == Some(Target::main_api_of(Mode::Tc))
}

fn shown(shared: &Shared, settings: &Settings) -> Shown {
    let kind = kind_of(settings);
    Shown {
        selected: selected(settings),
        url: text(settings, &[TEXTGEN, "server_urls", &kind]),
        model: text(settings, &[TEXTGEN, &text_model_key(&kind)]),
        kinds: Endpoint::ALL
            .iter()
            .map(|endpoint| Offered {
                id: endpoint.slug().to_owned(),
                name: display(*endpoint).to_owned(),
            })
            .collect(),
        instruct_on: enabled(settings, "instruct"),
        instruct: template(shared.data(), settings, Kind::Instruct, "instruct"),
        context: template(shared.data(), settings, Kind::Context, "context"),
        sysprompt_on: enabled(settings, "sysprompt"),
        sysprompt: template(shared.data(), settings, Kind::Sysprompt, "sysprompt"),
        preset: Picked {
            name: text(settings, &PRESET),
            names: Folder::new(shared.data(), Kind::TextGenSettings)
                .names()
                .unwrap_or_default(),
        },
        kind,
    }
}

/// Puts the template `name` of `kind` in place, as SillyTavern's own picker
/// does, keeping whether it is on.
fn pick(
    data: &DataDir,
    settings: &mut Settings,
    kind: Kind,
    key: &str,
    name: Option<&String>,
) -> Result<(), Error> {
    let Some(name) = name else {
        return Ok(());
    };
    let mut skipped = Skipped::new();
    load(data, settings, kind, name, key, None, &mut skipped);
    match skipped.first() {
        Some(problem) => Err(Error::new(Code::NotFound, problem.clone())),
        None => Ok(()),
    }
}

/// Selects the sampler preset `name`, as SillyTavern's own picker does: its
/// settings go into `textgenerationwebui_settings`, which is where a turn
/// reads the samplers it asks with, and `preset` names it so that SillyTavern
/// opens on the same preset.
fn select(data: &DataDir, settings: &mut Settings, name: Option<&String>) -> Result<(), Error> {
    let Some(name) = name else {
        return Ok(());
    };
    let fields = Folder::new(data, Kind::TextGenSettings).read(name)?;
    let held = settings
        .at(&[TEXTGEN])
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let mut block = TextCompletion::from_fields(&fields).over(&held);
    block.insert("preset".to_owned(), Value::from(name.as_str()));
    settings.set(&[TEXTGEN], Value::Object(block));
    Ok(())
}

/// The text completion connection.
#[utoipa::path(
    get,
    path = "/connection/text",
    operation_id = "readTextConnection",
    tag = "connection",
    responses((status = OK, description = "The text completion connection.", body = Shown)),
)]
async fn read(State(shared): State<Shared>) -> Result<axum::Json<Shown>, Error> {
    let settings = Settings::read_or_new(shared.data())?;
    Ok(axum::Json(shown(&shared, &settings)))
}

/// Sets the text completion connection up, as SillyTavern's API connections
/// and Advanced Formatting panels do: `main_api`, the server `type` with its
/// address, model and the selected preset's samplers under
/// `textgenerationwebui_settings`, and the templates and the system prompt
/// under `power_user`.
#[utoipa::path(
    put,
    path = "/connection/text",
    operation_id = "chooseTextConnection",
    tag = "connection",
    request_body = Chosen,
    responses(
        (status = OK, description = "The connection as kept.", body = Shown),
        (status = BAD_REQUEST, description = "No such text completion server type.", body = Failure),
        (status = NOT_FOUND, description = "No template or preset of that name.", body = Failure),
    ),
)]
async fn choose(
    State(shared): State<Shared>,
    Json(chosen): Json<Chosen>,
) -> Result<axum::Json<Shown>, Error> {
    if let Some(kind) = chosen
        .kind
        .as_deref()
        .filter(|kind| Endpoint::from_slug(kind).is_none())
    {
        return Err(Error::new(
            Code::BadRequest,
            format!("taverne cannot ask a {kind} text completion server yet: pick another"),
        ));
    }
    let kept = Settings::change::<_, Error>(shared.data(), |settings| {
        if let Some(selected) = chosen.selected {
            let mode = if selected { Mode::Tc } else { Mode::Cc };
            settings.set(&["main_api"], Value::from(Target::main_api_of(mode)));
        }
        if let Some(kind) = &chosen.kind {
            settings.set(&[TEXTGEN, "type"], Value::from(kind.as_str()));
        }
        let kind = kind_of(settings);
        if let Some(url) = &chosen.url {
            settings.set(
                &[TEXTGEN, "server_urls", &kind],
                json!(url.trim().trim_end_matches('/')),
            );
        }
        if let Some(model) = &chosen.model {
            settings.set(&[TEXTGEN, &text_model_key(&kind)], json!(model.trim()));
        }
        select(shared.data(), settings, chosen.preset.as_ref())?;
        for (key, state) in [
            ("instruct", chosen.instruct_on),
            ("sysprompt", chosen.sysprompt_on),
        ] {
            if let Some(on) = state {
                settings.set(&[POWER_USER, key, "enabled"], Value::Bool(on));
            }
        }
        for (kind, key, name) in [
            (Kind::Instruct, "instruct", &chosen.instruct),
            (Kind::Context, "context", &chosen.context),
            (Kind::Sysprompt, "sysprompt", &chosen.sysprompt),
        ] {
            pick(shared.data(), settings, kind, key, name.as_ref())?;
        }
        Ok(shown(&shared, settings))
    })?;
    Ok(axum::Json(kept))
}

/// Reads one instruct, context or system prompt template as JSON fields.
#[utoipa::path(
    get,
    path = "/connection/text/templates/{kind}/{name}",
    operation_id = "readTextTemplate",
    tag = "connection",
    params(
        ("kind" = String, Path, description = "`instruct`, `context` or `sysprompt`."),
        ("name" = String, Path, description = "The template's name."),
    ),
    responses(
        (status = OK, description = "The template's fields.", body = HashMap<String, Value>),
        (status = BAD_REQUEST, description = "No such template kind.", body = Failure),
        (status = NOT_FOUND, description = "No template of that name.", body = Failure),
    ),
)]
async fn read_template(
    State(shared): State<Shared>,
    Path((kind, name)): Path<(String, String)>,
) -> Result<axum::Json<Map<String, Value>>, Error> {
    let folder = match kind.as_str() {
        "instruct" => Kind::Instruct,
        "context" => Kind::Context,
        "sysprompt" => Kind::Sysprompt,
        _ => {
            return Err(Error::new(
                Code::BadRequest,
                format!("unknown template kind {kind:?}"),
            ));
        }
    };
    Ok(axum::Json(Folder::new(shared.data(), folder).read(&name)?))
}

/// The routes over the text completion connection.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(read, choose))
        .routes(routes!(read_template))
}
