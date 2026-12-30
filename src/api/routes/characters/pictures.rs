use axum::body::Bytes;
use axum::extract::rejection::QueryRejection;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use super::cards::cards;
use crate::api::app::pictures::{Pinned, shown};
use crate::api::error::{Code, Error, Failure};
use crate::api::state::Shared;
use crate::format::card::encode_uri;
use crate::format::picture::{Crop, as_png};
use crate::store::pictures::{Album, Size};

/// The largest picture or card a request may carry. Cards with a big picture
/// pass axum's default of 2 MB often enough.
pub(crate) const LARGEST_PICTURE: usize = 64 * 1024 * 1024;

const PNG: &str = "image/png";

/// The part of an uploaded picture to keep, as SillyTavern's cropper picks it.
/// Give all four of `x`, `y`, `width` and `height`, or none to keep the whole
/// picture.
#[derive(Debug, Default, Deserialize, IntoParams)]
#[serde(default)]
#[into_params(parameter_in = Query)]
pub struct Cropping {
    /// Pixels from the left edge to the kept part.
    pub x: Option<u32>,
    /// Pixels from the top edge to the kept part.
    pub y: Option<u32>,
    /// The kept part's width in pixels.
    pub width: Option<u32>,
    /// The kept part's height in pixels.
    pub height: Option<u32>,
    /// Resizes the kept part to 512 by 768, the size SillyTavern gives a card.
    pub resize: bool,
}

impl Cropping {
    /// The crop the query asks for, or `None` when it names none.
    pub(crate) fn read(asked: Result<Query<Self>, QueryRejection>) -> Result<Option<Crop>, Error> {
        let Query(asked) =
            asked.map_err(|refused| Error::new(Code::BadRequest, refused.body_text()))?;
        match (asked.x, asked.y, asked.width, asked.height) {
            (Some(x), Some(y), Some(width), Some(height)) => Ok(Some(Crop {
                x,
                y,
                width,
                height,
                resize: asked.resize,
            })),
            (None, None, None, None) => Ok(None),
            _ => Err(Error::new(
                Code::BadRequest,
                "a crop gives all of x, y, width and height, or none of them",
            )),
        }
    }
}

const JSON: &str = "application/json";

/// A character's picture in full size, the PNG with its card in it.
#[utoipa::path(
    get,
    path = "/characters/{card}/picture",
    operation_id = "readPicture",
    tag = "characters",
    params(("card" = String, Path, description = "The card's file name without `.png`."), Pinned),
    responses(
        (status = OK, description = "The PNG.", body = Vec<u8>, content_type = "image/png"),
        (status = NOT_MODIFIED, description = "The browser's copy is this version."),
        (status = NOT_FOUND, description = "No such card.", body = Failure),
    ),
)]
async fn picture(
    State(shared): State<Shared>,
    Path(card): Path<String>,
    Query(pinned): Query<Pinned>,
    asked: HeaderMap,
) -> Result<Response, Error> {
    let named = format!("{card}.png");
    shown(
        &shared,
        Album::Characters,
        named,
        Size::Whole,
        pinned,
        &asked,
    )
    .await
}

/// Puts a character's card into a new picture, under the same file name.
///
/// Every field of the card stays as it was. The picture may be cropped, and
/// resized to 512 by 768, on the way in; a picture that is not a PNG is
/// converted to one.
#[utoipa::path(
    put,
    path = "/characters/{card}/picture",
    operation_id = "replacePicture",
    tag = "characters",
    params(
        ("card" = String, Path, description = "The card's file name without `.png`."),
        Cropping,
    ),
    request_body(content = Vec<u8>, content_type = "image/png"),
    responses(
        (status = NO_CONTENT, description = "The card is in the new picture."),
        (status = BAD_REQUEST, description = "The body is no picture, or the crop is not one.", body = Failure),
        (status = NOT_FOUND, description = "No such card.", body = Failure),
    ),
)]
async fn replace(
    State(shared): State<Shared>,
    Path(card): Path<String>,
    cropping: Result<Query<Cropping>, QueryRejection>,
    body: Bytes,
) -> Result<StatusCode, Error> {
    let crop = Cropping::read(cropping)?;
    tokio::task::spawn_blocking(move || -> Result<(), Error> {
        let png = as_png(&body, crop)?;
        Ok(cards(&shared).set_picture(&card, &png)?)
    })
    .await??;
    Ok(StatusCode::NO_CONTENT)
}

/// A character's picture as a small thumbnail, cropped to 96 by 144.
///
/// The thumbnail is kept where SillyTavern keeps its own, and made again once
/// the card changes after it. It is a JPEG, or a PNG when SillyTavern made it
/// with its `thumbnails.format` set to `png`.
#[utoipa::path(
    get,
    path = "/characters/{card}/thumbnail",
    operation_id = "readThumbnail",
    tag = "characters",
    params(("card" = String, Path, description = "The card's file name without `.png`."), Pinned),
    responses(
        (status = OK, description = "The thumbnail.", body = Vec<u8>, content_type = "image/jpeg"),
        (status = NOT_MODIFIED, description = "The browser's copy is this version."),
        (status = NOT_FOUND, description = "No such card.", body = Failure),
    ),
)]
async fn thumbnail(
    State(shared): State<Shared>,
    Path(card): Path<String>,
    Query(pinned): Query<Pinned>,
    asked: HeaderMap,
) -> Result<Response, Error> {
    let named = format!("{card}.png");
    shown(
        &shared,
        Album::Characters,
        named,
        Size::Thumbnail,
        pinned,
        &asked,
    )
    .await
}

/// A character's picture to show large, a 512 by 768 JPEG cropped from it:
/// the card's own size, at a small part of the PNG's bytes, and without the
/// card. Kept in `thumbnails/portrait-top/characters`, and made again once the
/// card changes after it.
#[utoipa::path(
    get,
    path = "/characters/{card}/portrait",
    operation_id = "readPortrait",
    tag = "characters",
    params(("card" = String, Path, description = "The card's file name without `.png`."), Pinned),
    responses(
        (status = OK, description = "The portrait.", body = Vec<u8>, content_type = "image/jpeg"),
        (status = NOT_MODIFIED, description = "The browser's copy is this version."),
        (status = NOT_FOUND, description = "No such card.", body = Failure),
    ),
)]
async fn portrait(
    State(shared): State<Shared>,
    Path(card): Path<String>,
    Query(pinned): Query<Pinned>,
    asked: HeaderMap,
) -> Result<Response, Error> {
    let named = format!("{card}.png");
    shown(
        &shared,
        Album::Characters,
        named,
        Size::Portrait,
        pinned,
        &asked,
    )
    .await
}

/// What [`export`] hands out.
#[derive(Clone, Copy, Debug, Default, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = characters::ExportFormat)]
pub enum Format {
    /// The PNG card, picture and all.
    #[default]
    Png,
    /// The card alone, as SillyTavern's JSON export writes it.
    Json,
}

/// Which file [`export`] hands out.
#[derive(Debug, Default, Deserialize, IntoParams)]
#[serde(default)]
#[into_params(parameter_in = Query)]
pub struct Export {
    #[param(inline)]
    pub format: Format,
}

/// A character's card to share, as a PNG or as JSON, without what is the
/// user's own.
///
/// The card is no favourite and names no chat, as SillyTavern's export leaves
/// it; the picture and every other key are the stored ones. The JSON card is
/// indented by four spaces, as SillyTavern writes it.
#[utoipa::path(
    get,
    path = "/characters/{card}/export",
    operation_id = "exportCharacter",
    tag = "characters",
    params(
        ("card" = String, Path, description = "The card's file name without `.png`."),
        Export,
    ),
    responses(
        (status = OK, description = "The card.", content(
            (Vec<u8> = "image/png"),
            (Object = "application/json"),
        )),
        (status = BAD_REQUEST, description = "No such format.", body = Failure),
        (status = NOT_FOUND, description = "No such card.", body = Failure),
    ),
)]
async fn export(
    State(shared): State<Shared>,
    Path(card): Path<String>,
    asked: Result<Query<Export>, QueryRejection>,
) -> Result<Response, Error> {
    let Query(asked) =
        asked.map_err(|refused| Error::new(Code::BadRequest, refused.body_text()))?;
    let characters = cards(&shared);
    let named = card.clone();
    let (kind, extension, body) = tokio::task::spawn_blocking(move || -> Result<_, Error> {
        Ok(match asked.format {
            Format::Png => (PNG, "png", characters.export(&named)?),
            Format::Json => (JSON, "json", characters.export_json(&named)?.into_bytes()),
        })
    })
    .await??;
    let disposition = format!("attachment; filename=\"{}.{extension}\"", encode_uri(&card));
    Ok((
        [
            (header::CONTENT_TYPE, kind.to_owned()),
            (header::CONTENT_DISPOSITION, disposition),
        ],
        body,
    )
        .into_response())
}

/// The routes over the characters' pictures.
pub fn routes(max_upload: Option<usize>) -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(picture, replace))
        .routes(routes!(thumbnail))
        .routes(routes!(portrait))
        .routes(routes!(export))
        .layer(crate::api::guard::body_limit(LARGEST_PICTURE, max_upload))
}
