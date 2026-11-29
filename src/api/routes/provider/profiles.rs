use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::{Code, Error, Failure, Json};
use crate::api::state::Shared;
use crate::store::settings::file::Settings;
use crate::store::settings::profiles::connection;
use crate::store::settings::profiles::profile::{Mode, Profile, Profiles};

/// The connection profiles and which one was applied last.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = profiles::Listed)]
pub struct Listed {
    /// The id of the profile applied last, if it is still there.
    pub selected: Option<String>,
    pub profiles: Vec<Profile>,
}

/// A profile to make from the connection the settings hold now.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = profiles::Captured)]
pub struct Captured {
    pub name: String,
    #[serde(default)]
    pub mode: Mode,
}

/// A profile as applied.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = profiles::Applied)]
pub struct Applied {
    pub profile: Profile,
    /// The settings the profile names that were left as they were, and why:
    /// a preset, template or key the data folder lacks, or a setting taverne
    /// does not switch yet.
    pub skipped: Vec<String>,
}

fn named(mut profile: Profile) -> Result<Profile, Error> {
    profile.name = profile.name.trim().to_owned();
    if profile.name.is_empty() {
        return Err(Error::new(Code::BadRequest, "the profile has no name"));
    }
    Ok(profile)
}

fn no_profile(id: &str) -> Error {
    Error::new(Code::NotFound, format!("no connection profile {id:?}"))
}

/// The connection profiles, as SillyTavern's connection manager keeps them in
/// the settings.
#[utoipa::path(
    get,
    path = "/profiles",
    tag = "profiles",
    operation_id = "listProfiles",
    responses((status = OK, description = "The profiles.", body = Listed)),
)]
async fn list(State(shared): State<Shared>) -> Result<axum::Json<Listed>, Error> {
    let settings = Settings::read_or_new(shared.data())?;
    Ok(axum::Json(Listed {
        selected: Profiles::selected(&settings),
        profiles: Profiles::list(&settings),
    }))
}

/// Adds a profile with the settings the request names. The server gives it
/// its id.
#[utoipa::path(
    post,
    path = "/profiles",
    tag = "profiles",
    operation_id = "addProfile",
    request_body = Profile,
    responses(
        (status = OK, description = "The profile as kept.", body = Profile),
        (status = BAD_REQUEST, description = "The profile has no name.", body = Failure),
    ),
)]
async fn add(
    State(shared): State<Shared>,
    Json(profile): Json<Profile>,
) -> Result<axum::Json<Profile>, Error> {
    let profile = named(profile)?;
    let kept = Settings::change::<_, Error>(shared.data(), |settings| {
        Ok(Profiles::add(settings, profile))
    })?;
    Ok(axum::Json(kept))
}

/// Adds a profile of the connection the settings hold now: its provider,
/// model, preset, key and, for text completion, templates.
#[utoipa::path(
    post,
    path = "/profiles/capture",
    tag = "profiles",
    operation_id = "captureProfile",
    request_body = Captured,
    responses(
        (status = OK, description = "The profile as kept.", body = Profile),
        (status = BAD_REQUEST, description = "The profile has no name.", body = Failure),
    ),
)]
async fn capture(
    State(shared): State<Shared>,
    Json(asked): Json<Captured>,
) -> Result<axum::Json<Profile>, Error> {
    let secrets = shared.secrets()?;
    let kept = Settings::change::<_, Error>(shared.data(), |settings| {
        let profile = named(connection::capture(
            settings,
            &secrets,
            asked.mode,
            &asked.name,
        ))?;
        Ok(Profiles::add(settings, profile))
    })?;
    Ok(axum::Json(kept))
}

/// Replaces the settings of the profile `id`.
#[utoipa::path(
    put,
    path = "/profiles/{id}",
    tag = "profiles",
    operation_id = "replaceProfile",
    params(("id" = String, Path, description = "The profile's id.")),
    request_body = Profile,
    responses(
        (status = OK, description = "The profile as kept.", body = Profile),
        (status = BAD_REQUEST, description = "The profile has no name.", body = Failure),
        (status = NOT_FOUND, description = "No such profile.", body = Failure),
    ),
)]
async fn replace(
    State(shared): State<Shared>,
    Path(id): Path<String>,
    Json(profile): Json<Profile>,
) -> Result<axum::Json<Profile>, Error> {
    let profile = named(Profile {
        id: id.clone(),
        ..profile
    })?;
    Settings::change::<_, Error>(shared.data(), |settings| {
        if Profiles::replace(settings, &profile) {
            Ok(())
        } else {
            Err(no_profile(&id))
        }
    })?;
    Ok(axum::Json(profile))
}

/// Takes the profile `id` out.
#[utoipa::path(
    delete,
    path = "/profiles/{id}",
    tag = "profiles",
    operation_id = "deleteProfile",
    params(("id" = String, Path, description = "The profile's id.")),
    responses(
        (status = NO_CONTENT, description = "The profile is gone."),
        (status = NOT_FOUND, description = "No such profile.", body = Failure),
    ),
)]
async fn delete(State(shared): State<Shared>, Path(id): Path<String>) -> Result<StatusCode, Error> {
    Settings::change::<_, Error>(shared.data(), |settings| {
        if Profiles::remove(settings, &id) {
            Ok(())
        } else {
            Err(no_profile(&id))
        }
    })?;
    Ok(StatusCode::NO_CONTENT)
}

/// Switches to the profile `id`: its provider, model, preset, templates and
/// key become the ones in use, in the settings and `secrets.json` both, so
/// SillyTavern opens on the same connection.
#[utoipa::path(
    post,
    path = "/profiles/{id}/apply",
    tag = "profiles",
    operation_id = "applyProfile",
    params(("id" = String, Path, description = "The profile's id.")),
    responses(
        (status = OK, description = "The profile is applied.", body = Applied),
        (status = NOT_FOUND, description = "No such profile.", body = Failure),
    ),
)]
async fn apply(
    State(shared): State<Shared>,
    Path(id): Path<String>,
) -> Result<axum::Json<Applied>, Error> {
    let mut secrets = shared.secrets()?;
    let applied = Settings::change::<_, Error>(shared.data(), |settings| {
        let profile = Profiles::get(settings, &id).ok_or_else(|| no_profile(&id))?;
        let skipped = connection::apply(&profile, shared.data(), settings, &mut secrets);
        Ok(Applied { profile, skipped })
    })?;
    if applied.profile.secret_id.is_some() {
        secrets.save(shared.data())?;
    }
    Ok(axum::Json(applied))
}

/// The routes over the connection profiles.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(list, add))
        .routes(routes!(capture))
        .routes(routes!(replace, delete))
        .routes(routes!(apply))
}
