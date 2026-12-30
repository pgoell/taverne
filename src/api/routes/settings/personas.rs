use axum::body::Bytes;
use axum::extract::rejection::QueryRejection;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::app::pictures::{Pinned, shown};
use crate::api::error::{Code, Error, Failure, Json};
use crate::api::routes::characters::pictures::{Cropping, LARGEST_PICTURE};
use crate::api::state::Shared;
use crate::format::picture::as_png;
use crate::store::data_dir::Kind;
use crate::store::pictures::{Album, Pictures, Size};
use crate::store::settings::file::Settings;
use crate::store::settings::personas::{self, Persona, Position, Role};

/// What a persona is, apart from which picture file names it. The numbers are
/// the ones SillyTavern's settings hold, so a number taverne knows no name for
/// still reads and writes unchanged.
#[derive(Debug, Deserialize, Serialize, ToSchema)]
#[schema(as = personas::Fields)]
#[serde(default)]
pub struct Fields {
    /// The name the user writes under.
    pub name: String,
    /// The text that goes in the prompt.
    pub description: String,
    /// Where the description goes: 0 in the prompt, 1 after the character
    /// definition, 2 at the top of the author's note, 3 at the bottom of it,
    /// 4 at `depth` messages from the end, 9 nowhere.
    pub position: i64,
    /// How many messages from the end the description goes in at, for
    /// position 4.
    pub depth: i64,
    /// Whose turn the description goes in as, for position 4: 0 system,
    /// 1 user, 2 assistant.
    pub role: i64,
    /// The name of the lorebook the persona brings, empty for none.
    pub lorebook: String,
    /// What the user calls the persona in the UI, empty for none.
    pub title: String,
}

/// A persona, and the picture file whose name the settings hold it under.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = personas::Shown)]
pub struct Shown {
    /// The file name of the persona's picture in the `User Avatars` folder,
    /// which is also the key the settings hold the persona under.
    pub avatar: String,
    #[serde(flatten)]
    pub fields: Fields,
}

/// Every persona, with the two the settings single out.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = personas::Listed)]
pub struct Listed {
    pub personas: Vec<Shown>,
    /// The avatar of the persona SillyTavern has selected, `user_avatar`.
    pub active: Option<String>,
    /// The avatar of the persona a new chat is written with,
    /// `default_persona`.
    pub default: Option<String>,
}

/// Which persona a new chat is written with.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = personas::Picked)]
pub struct Picked {
    /// The avatar of a listed persona, or nothing to leave a new chat to the
    /// selected persona.
    #[serde(default)]
    pub avatar: Option<String>,
}

impl Default for Fields {
    fn default() -> Self {
        Self::of(&Persona::default())
    }
}

impl Fields {
    fn of(persona: &Persona) -> Self {
        Self {
            name: persona.name.clone(),
            description: persona.description.clone(),
            position: persona.position.number(),
            depth: persona.depth,
            role: persona.role.number(),
            lorebook: persona.lorebook.clone(),
            title: persona.title.clone(),
        }
    }

    fn persona(self, avatar: &str) -> Persona {
        Persona {
            avatar: avatar.to_owned(),
            name: self.name,
            description: self.description,
            position: Position::of(self.position),
            depth: self.depth,
            role: Role::of(self.role),
            lorebook: self.lorebook,
            title: self.title,
        }
    }
}

impl Shown {
    fn of(persona: &Persona) -> Self {
        Self {
            avatar: persona.avatar.clone(),
            fields: Fields::of(persona),
        }
    }
}

/// Every persona the user writes as.
///
/// The order is the one the settings list them in, which is the order
/// SillyTavern shows.
#[utoipa::path(
    get,
    path = "/personas",
    operation_id = "listPersonas",
    tag = "personas",
    responses((status = OK, description = "The personas.", body = Listed)),
)]
async fn list(State(shared): State<Shared>) -> Result<axum::Json<Listed>, Error> {
    let settings = shared.settings()?;
    Ok(axum::Json(Listed {
        personas: personas::all(&settings).iter().map(Shown::of).collect(),
        active: personas::active(&settings).map(|found| found.avatar),
        default: personas::default(&settings).map(|found| found.avatar),
    }))
}

/// Writes a persona under the picture file name `avatar`.
///
/// One route creates and changes, because `avatar` is the key the client
/// picks: writing to a name no persona has adds that persona, and writing to
/// one that is there replaces the fields taverne knows and leaves every other
/// key SillyTavern holds there. The picture itself is not written.
#[utoipa::path(
    put,
    path = "/personas/{avatar}",
    operation_id = "writePersona",
    tag = "personas",
    params(("avatar" = String, Path, description = "The persona's picture file name.")),
    request_body = Fields,
    responses(
        (status = OK, description = "The persona as it now stands.", body = Shown),
        (status = BAD_REQUEST, description = "No file can be named that.", body = Failure),
    ),
)]
async fn write(
    State(shared): State<Shared>,
    Path(avatar): Path<String>,
    Json(fields): Json<Fields>,
) -> Result<axum::Json<Shown>, Error> {
    nameable(&shared, &avatar)?;
    let persona = fields.persona(&avatar);
    Settings::change::<_, Error>(shared.data(), |settings| {
        personas::save(settings, &persona);
        Ok(())
    })?;
    Ok(axum::Json(Shown::of(&persona)))
}

/// Takes a persona out of the settings.
///
/// The persona's picture file stays in the `User Avatars` folder, and
/// `default_persona` is cleared when it named this persona.
#[utoipa::path(
    delete,
    path = "/personas/{avatar}",
    operation_id = "deletePersona",
    tag = "personas",
    params(("avatar" = String, Path, description = "The persona's picture file name.")),
    responses(
        (status = NO_CONTENT, description = "The persona is gone."),
        (status = NOT_FOUND, description = "No persona of that avatar.", body = Failure),
    ),
)]
async fn delete(
    State(shared): State<Shared>,
    Path(avatar): Path<String>,
) -> Result<StatusCode, Error> {
    Settings::change(shared.data(), |settings| {
        personas::remove(settings, &avatar)
            .map(|_| ())
            .ok_or_else(|| missing(&avatar))
    })?;
    Ok(StatusCode::NO_CONTENT)
}

/// Picks the persona a new chat is written with.
#[utoipa::path(
    put,
    path = "/personas/default",
    operation_id = "pickDefaultPersona",
    tag = "personas",
    request_body = Picked,
    responses(
        (status = NO_CONTENT, description = "The default persona is set."),
        (status = NOT_FOUND, description = "No persona of that avatar.", body = Failure),
    ),
)]
async fn pick_default(
    State(shared): State<Shared>,
    Json(picked): Json<Picked>,
) -> Result<StatusCode, Error> {
    Settings::change(shared.data(), |settings| match picked.avatar {
        Some(avatar) => personas::set_default(settings, &avatar)
            .map(|_| ())
            .ok_or_else(|| missing(&avatar)),
        None => {
            personas::clear_default(settings);
            Ok(())
        }
    })?;
    Ok(StatusCode::NO_CONTENT)
}

/// The file names of every picture in the `User Avatars` folder, whether a
/// persona has it or not.
#[utoipa::path(
    get,
    path = "/personas/pictures",
    operation_id = "listPersonaPictures",
    tag = "personas",
    responses((status = OK, description = "The file names, sorted.", body = Vec<String>)),
)]
async fn pictures(State(shared): State<Shared>) -> Result<axum::Json<Vec<String>>, Error> {
    Ok(axum::Json(album(&shared).list(Album::Personas)?))
}

/// A persona's picture in full size.
#[utoipa::path(
    get,
    path = "/personas/{avatar}/picture",
    operation_id = "readPersonaPicture",
    tag = "personas",
    params(("avatar" = String, Path, description = "The persona's picture file name."), Pinned),
    responses(
        (status = OK, description = "The picture.", body = Vec<u8>, content_type = "image/png"),
        (status = NOT_MODIFIED, description = "The browser's copy is this version."),
        (status = NOT_FOUND, description = "No picture of that name.", body = Failure),
    ),
)]
async fn picture(
    State(shared): State<Shared>,
    Path(avatar): Path<String>,
    Query(pinned): Query<Pinned>,
    asked: HeaderMap,
) -> Result<Response, Error> {
    shown(
        &shared,
        Album::Personas,
        avatar,
        Size::Whole,
        pinned,
        &asked,
    )
    .await
}

/// Writes a persona's picture, over the one of that name if there is one.
///
/// The picture is stored as a PNG, as SillyTavern stores it, whatever format
/// it came in, and may be cropped, and resized to 512 by 768, on the way in.
/// Its thumbnail is made again on the next request for it. No persona needs to
/// have the name yet.
#[utoipa::path(
    put,
    path = "/personas/{avatar}/picture",
    operation_id = "replacePersonaPicture",
    tag = "personas",
    params(
        ("avatar" = String, Path, description = "The persona's picture file name, such as `user.png`."),
        Cropping,
    ),
    request_body(content = Vec<u8>, content_type = "image/png"),
    responses(
        (status = NO_CONTENT, description = "The picture is written."),
        (status = BAD_REQUEST, description = "The body is no picture, the crop is not one, or the name is no picture's.", body = Failure),
    ),
)]
async fn replace_picture(
    State(shared): State<Shared>,
    Path(avatar): Path<String>,
    cropping: Result<Query<Cropping>, QueryRejection>,
    body: Bytes,
) -> Result<StatusCode, Error> {
    let crop = Cropping::read(cropping)?;
    tokio::task::spawn_blocking(move || -> Result<String, Error> {
        let png = as_png(&body, crop)?;
        Ok(album(&shared).write(Album::Personas, &avatar, &png)?)
    })
    .await??;
    Ok(StatusCode::NO_CONTENT)
}

/// Removes a persona's picture and its thumbnail. The persona stays, and shows
/// the default picture.
#[utoipa::path(
    delete,
    path = "/personas/{avatar}/picture",
    operation_id = "deletePersonaPicture",
    tag = "personas",
    params(("avatar" = String, Path, description = "The persona's picture file name.")),
    responses(
        (status = NO_CONTENT, description = "The picture is gone."),
        (status = NOT_FOUND, description = "No picture of that name.", body = Failure),
    ),
)]
async fn delete_picture(
    State(shared): State<Shared>,
    Path(avatar): Path<String>,
) -> Result<StatusCode, Error> {
    album(&shared).delete(Album::Personas, &avatar)?;
    Ok(StatusCode::NO_CONTENT)
}

/// A persona's picture as a small thumbnail, cropped to 96 by 144.
///
/// The thumbnail is kept where SillyTavern keeps its own, and made again once
/// the picture changes after it.
#[utoipa::path(
    get,
    path = "/personas/{avatar}/thumbnail",
    operation_id = "readPersonaThumbnail",
    tag = "personas",
    params(("avatar" = String, Path, description = "The persona's picture file name."), Pinned),
    responses(
        (status = OK, description = "The thumbnail.", body = Vec<u8>, content_type = "image/jpeg"),
        (status = NOT_MODIFIED, description = "The browser's copy is this version."),
        (status = NOT_FOUND, description = "No picture of that name.", body = Failure),
    ),
)]
async fn thumbnail(
    State(shared): State<Shared>,
    Path(avatar): Path<String>,
    Query(pinned): Query<Pinned>,
    asked: HeaderMap,
) -> Result<Response, Error> {
    shown(
        &shared,
        Album::Personas,
        avatar,
        Size::Thumbnail,
        pinned,
        &asked,
    )
    .await
}

fn album(shared: &Shared) -> Pictures {
    Pictures::new(shared.data().clone())
}

fn missing(avatar: &str) -> Error {
    Error::new(Code::NotFound, format!("no persona {avatar:?}"))
}

/// Refuses an avatar that no file in the `User Avatars` folder could be named,
/// because the settings hold a persona under its picture's file name.
fn nameable(shared: &Shared, avatar: &str) -> Result<(), Error> {
    shared.data().file(Kind::UserAvatars, &[avatar])?;
    Ok(())
}

/// The routes over the personas the user writes as.
pub fn routes(max_upload: Option<usize>) -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(list))
        .routes(routes!(pick_default))
        .routes(routes!(write, delete))
        .routes(routes!(pictures))
        .routes(routes!(picture, replace_picture, delete_picture))
        .routes(routes!(thumbnail))
        .layer(crate::api::guard::body_limit(LARGEST_PICTURE, max_upload))
}
