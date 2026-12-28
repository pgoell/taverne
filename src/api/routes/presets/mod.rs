/// The quick reply sets, which SillyTavern's own settings call
/// `quickReplyPresets`, and which sets each chat shows.
pub mod quick_replies;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::{Code, Error, Failure, Json};
use crate::api::state::Shared;
use crate::store::data_dir::Kind;
use crate::store::presets::chat_completion::{
    ORDER_CHARACTER, OrderEntry, Preset, Prompt, PromptOrder,
};
use crate::store::presets::folder::Folder;
use crate::store::settings::file::Settings;

/// Every chat completion preset, and the one the settings have selected.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = presets::Listed)]
pub struct Listed {
    pub names: Vec<String>,
    /// The name in `oai_settings.preset_settings_openai`, whether or not a
    /// preset of that name is there.
    pub active: Option<String>,
}

/// Which preset the settings select.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = presets::Picked)]
pub struct Picked {
    pub name: String,
}

/// What a client may change about one prompt of a preset. Every other key the
/// prompt holds stays as the file had it, and so does whether the prompt is
/// on, which the order decides.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = presets::Changed)]
#[serde(default)]
pub struct Changed {
    pub name: String,
    /// `system`, `user` or `assistant`.
    pub role: String,
    pub content: String,
    /// 0 to leave the prompt where the order puts it, 1 to inject it
    /// `injection_depth` messages from the end of the chat.
    pub injection_position: i64,
    pub injection_depth: i64,
    pub injection_order: i64,
    pub forbid_overrides: bool,
}

/// The order the prompts go into the request in, and which of them are on.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = presets::Ordered)]
pub struct Ordered {
    pub order: Vec<Entry>,
}

/// One entry of an order: which prompt, and whether it is on.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = presets::Entry)]
pub struct Entry {
    pub identifier: String,
    #[serde(default)]
    pub enabled: bool,
}

impl Default for Changed {
    fn default() -> Self {
        let prompt = Prompt::default();
        Self {
            name: prompt.name,
            role: prompt.role,
            content: prompt.content,
            injection_position: prompt.injection_position,
            injection_depth: prompt.injection_depth,
            injection_order: prompt.injection_order,
            forbid_overrides: prompt.forbid_overrides,
        }
    }
}

/// The identifier of a prompt created in a preset.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = presets::Created)]
pub struct Created {
    pub identifier: String,
}

/// Every chat completion preset of the `OpenAI Settings` folder.
#[utoipa::path(
    get,
    path = "/presets/chat-completion",
    operation_id = "listPresets",
    tag = "presets",
    responses((status = OK, description = "The presets.", body = Listed)),
)]
async fn list(State(shared): State<Shared>) -> Result<axum::Json<Listed>, Error> {
    Ok(axum::Json(Listed {
        names: folder(&shared).names()?,
        active: shared.settings()?.preset().map(str::to_owned),
    }))
}

/// One chat completion preset, as its file holds it.
///
/// Every key of the file comes back, in the order the file has them, so that
/// a client can send it back unchanged.
#[utoipa::path(
    get,
    path = "/presets/chat-completion/{name}",
    operation_id = "readPreset",
    tag = "presets",
    params(("name" = String, Path, description = "The preset's name.")),
    responses(
        (status = OK, description = "The preset's keys.", body = HashMap<String, Value>),
        (status = NOT_FOUND, description = "No preset of that name.", body = Failure),
    ),
)]
async fn read(
    State(shared): State<Shared>,
    Path(name): Path<String>,
) -> Result<axum::Json<Map<String, Value>>, Error> {
    Ok(axum::Json(folder(&shared).read(&name)?))
}

/// Writes a chat completion preset, over a preset of that name if there is
/// one.
///
/// The keys are written in the order they arrive, with the bytes SillyTavern's
/// own save writes, so a preset read through this API and sent back lands as
/// the same file.
#[utoipa::path(
    put,
    path = "/presets/chat-completion/{name}",
    operation_id = "savePreset",
    tag = "presets",
    params(("name" = String, Path, description = "The preset's name.")),
    request_body = HashMap<String, Value>,
    responses(
        (status = NO_CONTENT, description = "The preset is written."),
        (status = BAD_REQUEST, description = "The body is no JSON object.", body = Failure),
    ),
)]
async fn save(
    State(shared): State<Shared>,
    Path(name): Path<String>,
    Json(body): Json<Value>,
) -> Result<StatusCode, Error> {
    let Value::Object(fields) = body else {
        return Err(Error::new(
            Code::BadRequest,
            "a preset is a JSON object of its keys",
        ));
    };
    folder(&shared).save(&name, &fields)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Deletes a chat completion preset.
#[utoipa::path(
    delete,
    path = "/presets/chat-completion/{name}",
    operation_id = "deletePreset",
    tag = "presets",
    params(("name" = String, Path, description = "The preset's name.")),
    responses(
        (status = NO_CONTENT, description = "The preset is gone."),
        (status = NOT_FOUND, description = "No preset of that name.", body = Failure),
    ),
)]
async fn delete(
    State(shared): State<Shared>,
    Path(name): Path<String>,
) -> Result<StatusCode, Error> {
    folder(&shared).delete(&name)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Selects the chat completion preset the next prompt is built from.
#[utoipa::path(
    put,
    path = "/presets/chat-completion/active",
    operation_id = "pickActivePreset",
    tag = "presets",
    request_body = Picked,
    responses(
        (status = NO_CONTENT, description = "The preset is selected."),
        (status = NOT_FOUND, description = "No preset of that name.", body = Failure),
    ),
)]
async fn pick_active(
    State(shared): State<Shared>,
    Json(picked): Json<Picked>,
) -> Result<StatusCode, Error> {
    folder(&shared).read(&picked.name)?;
    Settings::change::<_, Error>(shared.data(), |settings| {
        settings.set_preset(&picked.name);
        Ok(())
    })?;
    Ok(StatusCode::NO_CONTENT)
}

/// Changes one prompt of a chat completion preset.
///
/// The prompt keeps its place among the prompts and its place in the order,
/// and a prompt SillyTavern fills in from the chat keeps that too: only the
/// keys the body carries change.
#[utoipa::path(
    put,
    path = "/presets/chat-completion/{name}/prompts/{identifier}",
    operation_id = "changePresetPrompt",
    tag = "presets",
    params(
        ("name" = String, Path, description = "The preset's name."),
        ("identifier" = String, Path, description = "The prompt's identifier."),
    ),
    request_body = Changed,
    responses(
        (status = NO_CONTENT, description = "The prompt is changed."),
        (status = NOT_FOUND, description = "No such preset or prompt.", body = Failure),
    ),
)]
async fn change_prompt(
    State(shared): State<Shared>,
    Path((name, identifier)): Path<(String, String)>,
    Json(changed): Json<Changed>,
) -> Result<StatusCode, Error> {
    let folder = folder(&shared);
    let mut preset = Preset::from_fields(&folder.read(&name)?);
    let found = preset
        .prompts
        .iter_mut()
        .find(|prompt| prompt.identifier == identifier)
        .ok_or_else(|| Error::new(Code::NotFound, format!("no prompt {identifier:?}")))?;
    found.name = changed.name;
    found.role = changed.role;
    found.content = changed.content;
    found.injection_position = changed.injection_position;
    found.injection_depth = changed.injection_depth;
    found.injection_order = changed.injection_order;
    found.forbid_overrides = changed.forbid_overrides;
    folder.save(&name, &preset.to_fields())?;
    Ok(StatusCode::NO_CONTENT)
}

/// Creates a prompt in a chat completion preset and appends it to the order.
#[utoipa::path(
    post,
    path = "/presets/chat-completion/{name}/prompts",
    operation_id = "createPresetPrompt",
    tag = "presets",
    params(("name" = String, Path, description = "The preset's name.")),
    request_body = Changed,
    responses(
        (status = CREATED, description = "The prompt is created.", body = Created),
        (status = BAD_REQUEST, description = "The prompt has no name.", body = Failure),
        (status = NOT_FOUND, description = "No such preset.", body = Failure),
    ),
)]
async fn create_prompt(
    State(shared): State<Shared>,
    Path(name): Path<String>,
    Json(changed): Json<Changed>,
) -> Result<(StatusCode, axum::Json<Created>), Error> {
    if changed.name.trim().is_empty() {
        return Err(Error::new(Code::BadRequest, "a prompt needs a name"));
    }
    let folder = folder(&shared);
    let mut preset = Preset::from_fields(&folder.read(&name)?);
    let identifier = fresh_identifier(&preset);
    preset.prompts.push(Prompt {
        identifier: identifier.clone(),
        name: changed.name,
        role: changed.role,
        content: changed.content,
        injection_position: changed.injection_position,
        injection_depth: changed.injection_depth,
        injection_order: changed.injection_order,
        forbid_overrides: changed.forbid_overrides,
        ..Prompt::default()
    });
    let entry = OrderEntry {
        identifier: identifier.clone(),
        enabled: true,
    };
    match preset
        .prompt_order
        .iter_mut()
        .find(|list| list.character_id == ORDER_CHARACTER)
    {
        Some(list) => list.order.push(entry),
        None => preset.prompt_order.push(PromptOrder {
            character_id: ORDER_CHARACTER,
            order: vec![entry],
        }),
    }
    folder.save(&name, &preset.to_fields())?;
    Ok((StatusCode::CREATED, axum::Json(Created { identifier })))
}

/// Removes a custom prompt from a chat completion preset and its order.
#[utoipa::path(
    delete,
    path = "/presets/chat-completion/{name}/prompts/{identifier}",
    operation_id = "deletePresetPrompt",
    tag = "presets",
    params(
        ("name" = String, Path, description = "The preset's name."),
        ("identifier" = String, Path, description = "The prompt's identifier."),
    ),
    responses(
        (status = NO_CONTENT, description = "The prompt is deleted."),
        (status = BAD_REQUEST, description = "A marker or system prompt cannot be deleted.", body = Failure),
        (status = NOT_FOUND, description = "No such preset or prompt.", body = Failure),
    ),
)]
async fn delete_prompt(
    State(shared): State<Shared>,
    Path((name, identifier)): Path<(String, String)>,
) -> Result<StatusCode, Error> {
    let folder = folder(&shared);
    let mut preset = Preset::from_fields(&folder.read(&name)?);
    let Some(found) = preset.prompt(&identifier) else {
        return Err(Error::new(
            Code::NotFound,
            format!("no prompt {identifier:?}"),
        ));
    };
    if found.marker || found.system_prompt {
        return Err(Error::new(
            Code::BadRequest,
            "a marker or system prompt cannot be deleted",
        ));
    }
    preset
        .prompts
        .retain(|prompt| prompt.identifier != identifier);
    for list in &mut preset.prompt_order {
        list.order.retain(|entry| entry.identifier != identifier);
    }
    folder.save(&name, &preset.to_fields())?;
    Ok(StatusCode::NO_CONTENT)
}

fn fresh_identifier(preset: &Preset) -> String {
    let mut bytes = [0u8; 8];
    loop {
        getrandom::getrandom(&mut bytes).expect("the system has a random source");
        let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        let candidate = format!("taverne-{hex}");
        if preset.prompt(&candidate).is_none() {
            return candidate;
        }
    }
}

/// Sets the order the prompts of a chat completion preset go into the request
/// in, and which of them are on.
///
/// The order is written for the one character id SillyTavern's prompt manager
/// reads, and any other id the file holds keeps its own order.
#[utoipa::path(
    put,
    path = "/presets/chat-completion/{name}/order",
    operation_id = "setPromptOrder",
    tag = "presets",
    params(("name" = String, Path, description = "The preset's name.")),
    request_body = Ordered,
    responses(
        (status = NO_CONTENT, description = "The order is written."),
        (status = NOT_FOUND, description = "No preset of that name.", body = Failure),
    ),
)]
async fn set_order(
    State(shared): State<Shared>,
    Path(name): Path<String>,
    Json(ordered): Json<Ordered>,
) -> Result<StatusCode, Error> {
    let folder = folder(&shared);
    let mut preset = Preset::from_fields(&folder.read(&name)?);
    let order: Vec<OrderEntry> = ordered
        .order
        .into_iter()
        .map(|entry| OrderEntry {
            identifier: entry.identifier,
            enabled: entry.enabled,
        })
        .collect();
    match preset
        .prompt_order
        .iter_mut()
        .find(|list| list.character_id == ORDER_CHARACTER)
    {
        Some(list) => list.order = order,
        None => preset.prompt_order.push(PromptOrder {
            character_id: ORDER_CHARACTER,
            order,
        }),
    }
    folder.save(&name, &preset.to_fields())?;
    Ok(StatusCode::NO_CONTENT)
}

fn folder(shared: &Shared) -> Folder<'_> {
    Folder::new(shared.data(), Kind::OpenAiSettings)
}

/// The routes over the chat completion presets.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(list))
        .routes(routes!(pick_active))
        .routes(routes!(read, save, delete))
        .routes(routes!(create_prompt))
        .routes(routes!(change_prompt, delete_prompt))
        .routes(routes!(set_order))
}
