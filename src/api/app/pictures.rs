//! Pictures as answers: one copy of an album's picture, with an `ETag` and
//! the `Cache-Control` that lets a browser keep it.

use std::hash::{DefaultHasher, Hash, Hasher};

use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use utoipa::IntoParams;

use crate::api::error::{Code, Error};
use crate::api::state::Shared;
use crate::store::pictures::{Album, Pictures, Size};

/// How long a browser may keep a picture: asking again each time, so that a
/// change shows at once and an unchanged picture costs one empty answer, or
/// for a year when the URL names the version it wants.
pub(crate) const ASK_AGAIN: &str = "private, no-cache";
pub(crate) const KEEP: &str = "private, max-age=31536000, immutable";

const INERT: [(HeaderName, &str); 2] = [
    (
        header::CONTENT_SECURITY_POLICY,
        "sandbox; default-src 'none'",
    ),
    (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
];

/// Which version of a picture the URL asks for.
#[derive(Debug, Default, Deserialize, IntoParams)]
#[serde(default)]
#[into_params(parameter_in = Query)]
pub struct Pinned {
    /// Any text that changes when the picture does, such as a character's
    /// `modified`. With it the browser keeps the answer for a year and never
    /// asks again for that URL; without it, it asks each time and an
    /// unchanged picture answers 304.
    pub v: Option<String>,
}

/// The `size` copy of the album's picture `name` as an answer, with an `ETag`
/// and, when `asked` already holds that version, as 304 Not Modified without
/// reading the picture. A picture can be an SVG, which a browser that opens it
/// by itself runs as a page of taverne's, so the answer tells it to run
/// nothing. The file work runs off the async workers, so a page
/// of cold pictures cannot hold up the chats and lists asked for beside them.
pub(crate) async fn shown(
    shared: &Shared,
    album: Album,
    name: String,
    size: Size,
    pinned: Pinned,
    asked: &HeaderMap,
) -> Result<Response, Error> {
    let pictures = Pictures::new(shared.data().clone());
    let held = asked.get(header::IF_NONE_MATCH).cloned();
    let keep = if pinned.v.is_some() { KEEP } else { ASK_AGAIN };
    let answer = tokio::task::spawn_blocking(move || {
        let tag = format!("\"{}\"", pictures.version(album, &name)?);
        if held.is_some_and(|held| matches(&held, &tag)) {
            return Ok((
                StatusCode::NOT_MODIFIED,
                [
                    (header::ETAG, tag),
                    (header::CACHE_CONTROL, keep.to_owned()),
                ],
            )
                .into_response());
        }
        let picture = pictures.sized(album, &name, size)?;
        Ok((
            [
                (header::CONTENT_TYPE, picture.media_type.to_owned()),
                (header::ETAG, tag),
                (header::CACHE_CONTROL, keep.to_owned()),
            ],
            picture.bytes,
        )
            .into_response())
    })
    .await
    .map_err(|_| Error::new(Code::Internal, "the server failed to read a picture"))?;
    answer.map(|answer: Response| (INERT, answer).into_response())
}

/// Whether an `If-None-Match` list names `tag`, by RFC 9110's weak comparison
/// (<https://www.rfc-editor.org/rfc/rfc9110#section-13.1.2>).
fn matches(held: &HeaderValue, tag: &str) -> bool {
    held.to_str().is_ok_and(|held| {
        held.split(',')
            .map(|one| one.trim().trim_start_matches("W/"))
            .any(|one| one == "*" || one == tag)
    })
}

pub(crate) fn tagged(
    if_none_match: Option<&HeaderValue>,
    cache_control: &'static str,
    content_type: &'static str,
    bytes: Vec<u8>,
) -> Response {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    let tag = format!("\"{:x}-{:016x}\"", bytes.len(), hasher.finish());
    if if_none_match.is_some_and(|held| matches(held, &tag)) {
        return (
            StatusCode::NOT_MODIFIED,
            [
                (header::ETAG, tag),
                (header::CACHE_CONTROL, cache_control.to_owned()),
            ],
        )
            .into_response();
    }
    (
        [
            (header::CONTENT_TYPE, content_type.to_owned()),
            (header::ETAG, tag),
            (header::CACHE_CONTROL, cache_control.to_owned()),
        ],
        bytes,
    )
        .into_response()
}

pub(crate) fn pinned(query: Option<&str>) -> bool {
    query.is_some_and(|query| {
        query
            .split('&')
            .any(|pair| pair == "v" || pair.starts_with("v="))
    })
}
