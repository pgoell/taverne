//! The pictures, videos, sounds and files a message carries: uploaded, served
//! and deleted at the URL a message's `extra` names them by, under `/api`.

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::Response;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::app::pictures::{ASK_AGAIN, tagged};
use crate::api::error::{Code, Error, Failure};
use crate::api::routes::chats::answer::Asked;
use crate::api::routes::provider::data_bank::forget_chunks;
use crate::api::state::Shared;
use crate::format::chat::{Attachments, File, Media, MediaKind};
use crate::store::data_dir::attachments::{AttachmentError, Attachments as Store, LARGEST_MEDIA};

/// A picture, video or sound as a message's `extra.media` holds it.
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
#[schema(as = attachments::MediaEntry)]
pub struct MediaEntry {
    /// Where it is served, under `/api`.
    pub url: String,
    #[serde(rename = "type")]
    pub kind: Medium,
}

/// What kind of media an entry is.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, ToSchema)]
#[schema(as = attachments::Medium)]
#[serde(rename_all = "lowercase")]
pub enum Medium {
    Image,
    Video,
    Audio,
}

/// A file as a message's `extra.files` holds it.
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
#[schema(as = attachments::FileEntry)]
pub struct FileEntry {
    /// Where it is served, under `/api`.
    pub url: String,
    /// Its size in bytes.
    pub size: u64,
    /// The name it was uploaded under.
    pub name: String,
    /// When it was uploaded, in milliseconds since the Unix epoch.
    pub created: i64,
}

/// What a new message carries besides its text: entries an upload answered
/// with.
#[derive(Clone, Debug, Default, Deserialize, ToSchema)]
#[schema(as = attachments::Attached)]
pub struct Attached {
    #[serde(default)]
    pub media: Vec<MediaEntry>,
    #[serde(default)]
    pub files: Vec<FileEntry>,
}

impl Attached {
    pub fn is_empty(&self) -> bool {
        self.media.is_empty() && self.files.is_empty()
    }

    /// The attachments, each one checked to be kept by this server.
    pub(crate) fn checked(self, shared: &Shared) -> Result<Attachments, Error> {
        let store = Store::new(shared.data().clone());
        let urls = self.media.iter().map(|media| &media.url);
        if let Some(url) = urls
            .chain(self.files.iter().map(|file| &file.url))
            .find(|url| !store.exists(url))
        {
            return Err(Error::new(
                Code::BadRequest,
                format!("no attachment at {url:?}: upload it first"),
            ));
        }
        Ok(Attachments {
            media: self
                .media
                .into_iter()
                .map(|media| Media {
                    url: media.url,
                    kind: match media.kind {
                        Medium::Image => MediaKind::Image,
                        Medium::Video => MediaKind::Video,
                        Medium::Audio => MediaKind::Audio,
                    },
                })
                .collect(),
            files: self
                .files
                .into_iter()
                .map(|file| File {
                    url: file.url,
                    name: file.name,
                    size: file.size,
                    created: file.created,
                    text: None,
                })
                .collect(),
            inline: true,
        })
    }
}

impl From<AttachmentError> for Error {
    fn from(error: AttachmentError) -> Self {
        match error {
            AttachmentError::Missing(_) => Self::new(Code::NotFound, error.to_string()),
            AttachmentError::Data(inner) => inner.into(),
            _ => Self::new(Code::BadRequest, error.to_string()),
        }
    }
}

/// The name a file is uploaded under.
#[derive(Debug, Deserialize, IntoParams)]
pub struct Named {
    /// The file's own name, which is kept to show.
    name: String,
}

fn store(shared: &Shared) -> Store {
    Store::new(shared.data().clone())
}

fn now() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}

/// Keeps a picture, video or sound for the messages of a character.
///
/// The body is the file itself. Its kind comes from its bytes: PNG, JPEG,
/// GIF, WebP and BMP pictures, MP4 and WebM videos, and WAV, Ogg, FLAC and MP3
/// sounds are kept, anything else is turned down, as is a body past 32 MiB.
#[utoipa::path(
    post,
    path = "/user/images/{folder}",
    operation_id = "addMedia",
    tag = "attachments",
    params(("folder" = String, Path, description = "The folder it goes in, the character's name.")),
    request_body(content = Vec<u8>, content_type = "application/octet-stream"),
    responses(
        (status = CREATED, description = "Kept. Put the entry in the message's `attachments.media`.", body = MediaEntry),
        (status = BAD_REQUEST, description = "Too large, of a kind taverne keeps no media of, or a folder name that is no file name.", body = Failure),
    ),
)]
async fn add_media(
    State(shared): State<Shared>,
    Path(folder): Path<String>,
    body: Bytes,
) -> Result<(StatusCode, axum::Json<MediaEntry>), Error> {
    let media = store(&shared).add_media(&folder, &body, now())?;
    Ok((
        StatusCode::CREATED,
        axum::Json(MediaEntry {
            url: media.url,
            kind: match media.kind {
                MediaKind::Image => Medium::Image,
                MediaKind::Video => Medium::Video,
                MediaKind::Audio => Medium::Audio,
            },
        }),
    ))
}

/// Keeps a text file, whose text goes into the prompt ahead of the message
/// that carries it.
///
/// The body is the file itself, which must be UTF-8 text of at most 4 MiB.
/// It is stored under a name of the server's choosing.
#[utoipa::path(
    post,
    path = "/user/files",
    operation_id = "addFile",
    tag = "attachments",
    params(Named),
    request_body(content = Vec<u8>, content_type = "application/octet-stream"),
    responses(
        (status = CREATED, description = "Kept. Put the entry in the message's `attachments.files`.", body = FileEntry),
        (status = BAD_REQUEST, description = "Too large, or no UTF-8 text.", body = Failure),
    ),
)]
async fn add_file(
    State(shared): State<Shared>,
    Asked(named): Asked<Named>,
    body: Bytes,
) -> Result<(StatusCode, axum::Json<FileEntry>), Error> {
    let file = store(&shared).add_file(&named.name, &body, now())?;
    Ok((
        StatusCode::CREATED,
        axum::Json(FileEntry {
            url: file.url,
            size: file.size,
            name: file.name,
            created: file.created,
        }),
    ))
}

async fn served(shared: &Shared, url: String, asked: &HeaderMap) -> Result<Response, Error> {
    let store = store(shared);
    let stored = tokio::task::spawn_blocking(move || store.read(&url)).await??;
    let mut answer = tagged(
        asked.get(header::IF_NONE_MATCH),
        ASK_AGAIN,
        stored.mime,
        stored.bytes,
    );
    answer.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    Ok(answer)
}

/// A picture, video or sound, served with the type its bytes show.
#[utoipa::path(
    get,
    path = "/user/images/{folder}/{name}",
    operation_id = "readMedia",
    tag = "attachments",
    params(("folder" = String, Path), ("name" = String, Path)),
    responses(
        (status = OK, description = "The file.", body = Vec<u8>, content_type = "application/octet-stream"),
        (status = BAD_REQUEST, description = "A name that would leave the folder.", body = Failure),
        (status = NOT_FOUND, description = "No such file.", body = Failure),
    ),
)]
async fn media(
    State(shared): State<Shared>,
    Path((folder, name)): Path<(String, String)>,
    asked: HeaderMap,
) -> Result<Response, Error> {
    served(&shared, format!("user/images/{folder}/{name}"), &asked).await
}

/// Deletes a picture, video or sound. A message that names it goes without.
#[utoipa::path(
    delete,
    path = "/user/images/{folder}/{name}",
    operation_id = "deleteMedia",
    tag = "attachments",
    params(("folder" = String, Path), ("name" = String, Path)),
    responses(
        (status = NO_CONTENT, description = "Deleted."),
        (status = BAD_REQUEST, description = "A name that would leave the folder.", body = Failure),
        (status = NOT_FOUND, description = "No such file.", body = Failure),
    ),
)]
async fn delete_media(
    State(shared): State<Shared>,
    Path((folder, name)): Path<(String, String)>,
) -> Result<StatusCode, Error> {
    store(&shared).delete(&format!("user/images/{folder}/{name}"))?;
    Ok(StatusCode::NO_CONTENT)
}

/// A file, served as plain text.
#[utoipa::path(
    get,
    path = "/user/files/{name}",
    operation_id = "readFile",
    tag = "attachments",
    params(("name" = String, Path)),
    responses(
        (status = OK, description = "The file.", body = String, content_type = "text/plain"),
        (status = BAD_REQUEST, description = "A name that would leave the folder.", body = Failure),
        (status = NOT_FOUND, description = "No such file.", body = Failure),
    ),
)]
async fn file(
    State(shared): State<Shared>,
    Path(name): Path<String>,
    asked: HeaderMap,
) -> Result<Response, Error> {
    served(&shared, format!("user/files/{name}"), &asked).await
}

/// Deletes a file, and its chunks from the vector storage. A message or the
/// Data Bank that names it goes without.
#[utoipa::path(
    delete,
    path = "/user/files/{name}",
    operation_id = "deleteFile",
    tag = "attachments",
    params(("name" = String, Path)),
    responses(
        (status = NO_CONTENT, description = "Deleted."),
        (status = BAD_REQUEST, description = "A name that would leave the folder.", body = Failure),
        (status = NOT_FOUND, description = "No such file.", body = Failure),
    ),
)]
async fn delete_file(
    State(shared): State<Shared>,
    Path(name): Path<String>,
) -> Result<StatusCode, Error> {
    store(&shared).delete(&format!("user/files/{name}"))?;
    forget_chunks(&shared, &format!("/user/files/{name}")).await;
    Ok(StatusCode::NO_CONTENT)
}

/// The routes over attachments.
pub fn routes(max_upload: Option<usize>) -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(add_media))
        .routes(routes!(add_file))
        .routes(routes!(media, delete_media))
        .routes(routes!(file, delete_file))
        .layer(crate::api::guard::body_limit(LARGEST_MEDIA, max_upload))
}
