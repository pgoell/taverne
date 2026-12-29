use axum::extract::{Path, State};
use serde::Deserialize;
use serde_json::{Map, Value};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::{Code, Error, Failure, Json};
use crate::api::state::Shared;
use crate::store::settings::file::Settings;

use super::{GLOBAL_REGEX, Overview, build_overview};

/// Payload for creating or editing a global regex script.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = display::EditScript)]
#[serde(deny_unknown_fields)]
pub struct EditScript {
    pub name: String,
    pub find: String,
    #[serde(default)]
    pub replace: String,
    #[serde(default)]
    pub placement: Vec<i64>,
    #[serde(default)]
    pub disabled: bool,
    #[serde(default = "default_true")]
    pub markdown_only: bool,
    #[serde(default)]
    pub prompt_only: bool,
}

fn default_true() -> bool {
    true
}

/// Turns a global regex script on or off.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = display::ToggleScript)]
#[serde(deny_unknown_fields)]
pub struct ToggleScript {
    pub disabled: bool,
}

fn apply_fields(target: &mut Map<String, Value>, body: &EditScript) {
    let placement = if body.placement.is_empty() {
        vec![2]
    } else {
        body.placement.clone()
    };
    target.insert("scriptName".to_owned(), Value::from(body.name.trim()));
    target.insert("findRegex".to_owned(), Value::from(body.find.as_str()));
    target.insert(
        "replaceString".to_owned(),
        Value::from(body.replace.as_str()),
    );
    target.insert("placement".to_owned(), Value::from(placement));
    target.insert("disabled".to_owned(), Value::Bool(body.disabled));
    target.insert("markdownOnly".to_owned(), Value::Bool(body.markdown_only));
    target.insert("promptOnly".to_owned(), Value::Bool(body.prompt_only));
}

fn change_global<F>(shared: &Shared, edit: F) -> Result<Overview, Error>
where
    F: FnOnce(&mut Vec<Value>) -> Result<(), Error>,
{
    Settings::change::<_, Error>(shared.data(), |settings| {
        let mut all = settings
            .at(&GLOBAL_REGEX)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        edit(&mut all)?;
        settings.set(&GLOBAL_REGEX, Value::Array(all));
        Ok(build_overview(shared, settings))
    })
}

fn find_mut<'a>(all: &'a mut [Value], id: &str) -> Result<&'a mut Map<String, Value>, Error> {
    all.iter_mut()
        .find(|item| item.get("id").and_then(Value::as_str) == Some(id))
        .and_then(Value::as_object_mut)
        .ok_or_else(|| Error::new(Code::NotFound, format!("no regex script {id:?}")))
}

fn validate(body: &EditScript) -> Result<(), Error> {
    if body.name.trim().is_empty() || body.find.trim().is_empty() {
        return Err(Error::new(
            Code::BadRequest,
            "a script name and find pattern are required",
        ));
    }
    Ok(())
}

/// Enables or disables one global regex script in `extension_settings.regex`.
#[utoipa::path(
    put,
    path = "/regex/scripts/{id}",
    operation_id = "toggleRegexScript",
    tag = "regex",
    params(("id" = String, Path, description = "The script's identifier.")),
    request_body = ToggleScript,
    responses(
        (status = OK, description = "The updated overview.", body = Overview),
        (status = NOT_FOUND, description = "No global script with that id.", body = Failure),
    ),
)]
async fn toggle_script(
    State(shared): State<Shared>,
    Path(id): Path<String>,
    Json(body): Json<ToggleScript>,
) -> Result<axum::Json<Overview>, Error> {
    let kept = change_global(&shared, |all| {
        find_mut(all, &id)?.insert("disabled".to_owned(), Value::Bool(body.disabled));
        Ok(())
    })?;
    Ok(axum::Json(kept))
}

/// Creates a new global regex script in `extension_settings.regex`.
#[utoipa::path(
    post,
    path = "/regex/scripts",
    operation_id = "createRegexScript",
    tag = "regex",
    request_body = EditScript,
    responses(
        (status = OK, description = "The updated overview.", body = Overview),
        (status = BAD_REQUEST, description = "Missing script name or pattern.", body = Failure),
    ),
)]
async fn create_script(
    State(shared): State<Shared>,
    Json(body): Json<EditScript>,
) -> Result<axum::Json<Overview>, Error> {
    validate(&body)?;
    let kept = change_global(&shared, |all| {
        let mut entry = Map::new();
        entry.insert(
            "id".to_owned(),
            Value::from(crate::store::settings::secrets::id()),
        );
        entry.insert("trimStrings".to_owned(), Value::Array(Vec::new()));
        entry.insert("substituteRegex".to_owned(), Value::from(0));
        apply_fields(&mut entry, &body);
        all.push(Value::Object(entry));
        Ok(())
    })?;
    Ok(axum::Json(kept))
}

/// Updates an existing global regex script in `extension_settings.regex`.
#[utoipa::path(
    patch,
    path = "/regex/scripts/{id}",
    operation_id = "updateRegexScript",
    tag = "regex",
    params(("id" = String, Path, description = "The script's identifier.")),
    request_body = EditScript,
    responses(
        (status = OK, description = "The updated overview.", body = Overview),
        (status = BAD_REQUEST, description = "Missing script name or pattern.", body = Failure),
        (status = NOT_FOUND, description = "No global script with that id.", body = Failure),
    ),
)]
async fn update_script(
    State(shared): State<Shared>,
    Path(id): Path<String>,
    Json(body): Json<EditScript>,
) -> Result<axum::Json<Overview>, Error> {
    validate(&body)?;
    let kept = change_global(&shared, |all| {
        apply_fields(find_mut(all, &id)?, &body);
        Ok(())
    })?;
    Ok(axum::Json(kept))
}

/// Deletes a global regex script from `extension_settings.regex`.
#[utoipa::path(
    delete,
    path = "/regex/scripts/{id}",
    operation_id = "deleteRegexScript",
    tag = "regex",
    params(("id" = String, Path, description = "The script's identifier.")),
    responses(
        (status = OK, description = "The updated overview.", body = Overview),
        (status = NOT_FOUND, description = "No global script with that id.", body = Failure),
    ),
)]
async fn delete_script(
    State(shared): State<Shared>,
    Path(id): Path<String>,
) -> Result<axum::Json<Overview>, Error> {
    let kept = change_global(&shared, |all| {
        let before = all.len();
        all.retain(|item| item.get("id").and_then(Value::as_str) != Some(id.as_str()));
        if all.len() == before {
            return Err(Error::new(
                Code::NotFound,
                format!("no regex script {id:?}"),
            ));
        }
        Ok(())
    })?;
    Ok(axum::Json(kept))
}

pub(super) fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(create_script))
        .routes(routes!(toggle_script, update_script, delete_script))
}
