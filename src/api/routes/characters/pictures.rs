use axum::body::Bytes;
use axum::extract::rejection::QueryRejection;
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use utoipa::IntoParams;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use super::cards::cards;
use crate::api::error::{Code, Error, Failure};
use crate::api::state::Shared;
use crate::format::picture::{Crop, as_png};
use crate::store::pictures::{Album, Picture, Pictures};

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

/// `picture` as an answer, with its media type.
pub(crate) fn shown(picture: Picture) -> Response {
    ([(header::CONTENT_TYPE, picture.media_type)], picture.bytes).into_response()
}

/// A character's picture in full size, the PNG with its card in it.
#[utoipa::path(
    get,
    path = "/characters/{card}/picture",
    tag = "characters",
    params(("card" = String, Path, description = "The card's file name without `.png`.")),
    responses(
        (status = OK, description = "The PNG.", body = Vec<u8>, content_type = "image/png"),
        (status = NOT_FOUND, description = "No such card.", body = Failure),
    ),
)]
async fn picture(
    State(shared): State<Shared>,
    Path(card): Path<String>,
) -> Result<impl IntoResponse, Error> {
    Ok(([(header::CONTENT_TYPE, PNG)], cards(&shared).png(&card)?))
}

/// Puts a character's card into a new picture, under the same file name.
///
/// Every field of the card stays as it was. The picture may be cropped, and
/// resized to 512 by 768, on the way in; a picture that is not a PNG is
/// converted to one.
#[utoipa::path(
    put,
    path = "/characters/{card}/picture",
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
    let png = as_png(&body, Cropping::read(cropping)?)?;
    cards(&shared).set_picture(&card, &png)?;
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
    tag = "characters",
    params(("card" = String, Path, description = "The card's file name without `.png`.")),
    responses(
        (status = OK, description = "The thumbnail.", body = Vec<u8>, content_type = "image/jpeg"),
        (status = NOT_FOUND, description = "No such card.", body = Failure),
    ),
)]
async fn thumbnail(
    State(shared): State<Shared>,
    Path(card): Path<String>,
) -> Result<Response, Error> {
    let named = format!("{card}.png");
    let pictures = Pictures::new(shared.data().clone());
    Ok(shown(pictures.thumbnail(Album::Characters, &named)?))
}

/// A character's PNG card to share, without what is the user's own.
///
/// The card is no favourite and names no chat, as SillyTavern's export leaves
/// it; the picture and every other key are the stored ones.
#[utoipa::path(
    get,
    path = "/characters/{card}/export",
    tag = "characters",
    params(("card" = String, Path, description = "The card's file name without `.png`.")),
    responses(
        (status = OK, description = "The PNG card.", body = Vec<u8>, content_type = "image/png"),
        (status = NOT_FOUND, description = "No such card.", body = Failure),
    ),
)]
async fn export(
    State(shared): State<Shared>,
    Path(card): Path<String>,
) -> Result<impl IntoResponse, Error> {
    let png = cards(&shared).export(&card)?;
    let disposition = format!("attachment; filename=\"{}.png\"", encode_uri(&card));
    Ok((
        [
            (header::CONTENT_TYPE, PNG.to_owned()),
            (header::CONTENT_DISPOSITION, disposition),
        ],
        png,
    ))
}

/// `text` as JavaScript's `encodeURI` writes it, which is how SillyTavern
/// names the file in its export's `Content-Disposition`
/// (<https://tc39.es/ecma262/#sec-encodeuri-uri>). A quote or a byte outside
/// ASCII is escaped, so the header stays one valid quoted string.
fn encode_uri(text: &str) -> String {
    const KEPT: &[u8] = b"-_.!~*'();/?:@&=+$,#";
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || KEPT.contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The routes over the characters' pictures.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(picture, replace))
        .routes(routes!(thumbnail))
        .routes(routes!(export))
        .layer(DefaultBodyLimit::max(LARGEST_PICTURE))
}
