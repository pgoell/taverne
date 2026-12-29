use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::app::pictures::{Pinned, shown};
use crate::api::error::{Error, Failure, Json};
use crate::api::routes::characters::pictures::LARGEST_PICTURE;
use crate::api::state::Shared;
use crate::store::pictures::{Album, Pictures, Size};

/// The file name a background is stored under.
#[derive(Debug, Deserialize, Serialize, ToSchema)]
#[schema(as = backgrounds::Named)]
pub struct Named {
    pub name: String,
}

/// The file names of every background, sorted.
#[utoipa::path(
    get,
    path = "/backgrounds",
    operation_id = "listBackgrounds",
    tag = "backgrounds",
    responses((status = OK, description = "The file names.", body = Vec<String>)),
)]
async fn list(State(shared): State<Shared>) -> Result<axum::Json<Vec<String>>, Error> {
    Ok(axum::Json(album(&shared).list(Album::Backgrounds)?))
}

/// A background in full size.
#[utoipa::path(
    get,
    path = "/backgrounds/{name}",
    operation_id = "readBackground",
    tag = "backgrounds",
    params(("name" = String, Path, description = "The background's file name."), Pinned),
    responses(
        (status = OK, description = "The picture, of the media type its extension names.", body = Vec<u8>, content_type = "image/jpeg"),
        (status = NOT_MODIFIED, description = "The browser's copy is this version."),
        (status = NOT_FOUND, description = "No such background.", body = Failure),
    ),
)]
async fn picture(
    State(shared): State<Shared>,
    Path(name): Path<String>,
    Query(pinned): Query<Pinned>,
    asked: HeaderMap,
) -> Result<Response, Error> {
    shown(
        &shared,
        Album::Backgrounds,
        name,
        Size::Whole,
        pinned,
        &asked,
    )
    .await
}

/// Uploads a background, over the one of that name if there is one.
///
/// The bytes are stored as they came, as SillyTavern stores them. The name
/// loses the characters no file name may hold, and the answer says what it
/// became.
#[utoipa::path(
    put,
    path = "/backgrounds/{name}",
    operation_id = "uploadBackground",
    tag = "backgrounds",
    params(("name" = String, Path, description = "The file name, ending in a picture's extension such as `.jpg`.")),
    request_body(content = Vec<u8>, content_type = "image/jpeg"),
    responses(
        (status = OK, description = "The background is stored.", body = Named),
        (status = BAD_REQUEST, description = "The name is no picture's.", body = Failure),
    ),
)]
async fn upload(
    State(shared): State<Shared>,
    Path(name): Path<String>,
    body: Bytes,
) -> Result<axum::Json<Named>, Error> {
    let name = album(&shared).write(Album::Backgrounds, &name, &body)?;
    Ok(axum::Json(Named { name }))
}

/// Renames a background.
///
/// A chat locked to the old name keeps it, as in SillyTavern.
#[utoipa::path(
    post,
    path = "/backgrounds/{name}/rename",
    operation_id = "renameBackground",
    tag = "backgrounds",
    params(("name" = String, Path, description = "The background's file name.")),
    request_body = Named,
    responses(
        (status = OK, description = "The name it now has.", body = Named),
        (status = BAD_REQUEST, description = "The new name is no picture's.", body = Failure),
        (status = NOT_FOUND, description = "No such background.", body = Failure),
        (status = CONFLICT, description = "Another background has the new name.", body = Failure),
    ),
)]
async fn rename(
    State(shared): State<Shared>,
    Path(name): Path<String>,
    Json(to): Json<Named>,
) -> Result<axum::Json<Named>, Error> {
    let name = album(&shared).rename(Album::Backgrounds, &name, &to.name)?;
    Ok(axum::Json(Named { name }))
}

/// Deletes a background and its thumbnail.
#[utoipa::path(
    delete,
    path = "/backgrounds/{name}",
    operation_id = "deleteBackground",
    tag = "backgrounds",
    params(("name" = String, Path, description = "The background's file name.")),
    responses(
        (status = NO_CONTENT, description = "The background is gone."),
        (status = NOT_FOUND, description = "No such background.", body = Failure),
    ),
)]
async fn delete(
    State(shared): State<Shared>,
    Path(name): Path<String>,
) -> Result<StatusCode, Error> {
    album(&shared).delete(Album::Backgrounds, &name)?;
    Ok(StatusCode::NO_CONTENT)
}

/// A background as a small thumbnail, as many pixels as 160 by 90 in the
/// picture's own proportions.
///
/// The thumbnail is kept where SillyTavern keeps its own, and made again once
/// the background changes after it. A GIF, or a picture taverne cannot read,
/// comes back whole.
#[utoipa::path(
    get,
    path = "/backgrounds/{name}/thumbnail",
    operation_id = "readBackgroundThumbnail",
    tag = "backgrounds",
    params(("name" = String, Path, description = "The background's file name."), Pinned),
    responses(
        (status = OK, description = "The thumbnail.", body = Vec<u8>, content_type = "image/jpeg"),
        (status = NOT_MODIFIED, description = "The browser's copy is this version."),
        (status = NOT_FOUND, description = "No such background.", body = Failure),
    ),
)]
async fn thumbnail(
    State(shared): State<Shared>,
    Path(name): Path<String>,
    Query(pinned): Query<Pinned>,
    asked: HeaderMap,
) -> Result<Response, Error> {
    shown(
        &shared,
        Album::Backgrounds,
        name,
        Size::Thumbnail,
        pinned,
        &asked,
    )
    .await
}

fn album(shared: &Shared) -> Pictures {
    Pictures::new(shared.data().clone())
}

/// The routes over the backgrounds.
pub fn routes(max_upload: Option<usize>) -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(list))
        .routes(routes!(picture, upload, delete))
        .routes(routes!(rename))
        .routes(routes!(thumbnail))
        .layer(crate::api::guard::body_limit(LARGEST_PICTURE, max_upload))
}
