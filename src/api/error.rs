use axum::extract::{FromRequest, Request};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use serde::de::DeserializeOwned;
use tracing::error;
use utoipa::ToSchema;

use crate::format::picture::PictureError;
use crate::provider::error::ProviderError;
use crate::store::characters::CharacterError;
use crate::store::characters::sites::SiteError;
use crate::store::characters::sprites::SpriteError;
use crate::store::characters::stats::StatsError;
use crate::store::chats::{ChatError, GroupError};
use crate::store::data_dir::DataDirError;
use crate::store::data_dir::archive::ArchiveError;
use crate::store::index::IndexError;
use crate::store::pictures::AlbumError;
use crate::store::presets::folder::PresetError;
use crate::store::settings::file::SettingsError;
use crate::store::worlds::WorldsError;

/// What a failure of the server's own tells the client. The reason goes to the
/// log instead, as it names paths inside the server.
const FAILED: &str = "the server could not read or write its data folder";

/// What kind of failure an answer reports. A client branches on the code, and
/// the status of the answer follows from it.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Code {
    /// The request itself was not something the server could act on.
    BadRequest,
    /// No route answers there, or what the route named is not there.
    NotFound,
    /// A page of another site sent a request that would change something,
    /// which taverne takes from its own pages only.
    Forbidden,
    /// What the request would change has changed since the client read it,
    /// so reading it again gives what the change should be made against; or
    /// what it would make is already there, such as a file of the name it
    /// asked for.
    Conflict,
    /// The request body or downloaded file exceeds the configured upload limit.
    PayloadTooLarge,
    /// The workspace disk quota or vector storage item limit has been reached.
    QuotaExceeded,
    /// The server-wide limit on concurrent replies has been reached.
    TooManyRequests,
    /// The server failed at its own job, and nothing the client sent explains
    /// it.
    Internal,
    /// A service the server asked, such as the model provider, failed or
    /// turned it down. Sending the same request again may work.
    Upstream,
}

impl Code {
    fn status(self) -> StatusCode {
        match self {
            Self::BadRequest => StatusCode::BAD_REQUEST,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::Forbidden => StatusCode::FORBIDDEN,
            Self::Conflict => StatusCode::CONFLICT,
            Self::PayloadTooLarge | Self::QuotaExceeded => StatusCode::PAYLOAD_TOO_LARGE,
            Self::TooManyRequests => StatusCode::TOO_MANY_REQUESTS,
            Self::Internal => StatusCode::INTERNAL_SERVER_ERROR,
            Self::Upstream => StatusCode::BAD_GATEWAY,
        }
    }
}

/// Why a request failed. The code says what kind of failure it is, the message
/// is for a person to read.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[error("{message}")]
pub struct Error {
    code: Code,
    message: String,
}

impl Error {
    /// A failure of kind `code`, to tell the client about as `message`. The
    /// message reaches whoever sent the request, so it says what they can act
    /// on and nothing about the server's insides.
    pub fn new(code: Code, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

/// What a panic says, for the log line that stands in for its answer: the
/// text it carried, or `no message` for a payload of another type. Like every
/// reason of the server's own, it goes to the log and not to the client.
pub(crate) fn panic_reason(panic: &(dyn std::any::Any + Send)) -> &str {
    panic
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| panic.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("no message")
}

/// The answer to a failure of the server's own: the reason goes to the log,
/// and the client is told only that the server could not do its job.
fn failed(reason: &dyn std::error::Error) -> Error {
    error!(%reason, "a route failed at the server's own job");
    Error::new(Code::Internal, FAILED)
}

impl From<tokio::task::JoinError> for Error {
    /// Work moved off the async workers that panicked or was cancelled.
    fn from(error: tokio::task::JoinError) -> Self {
        failed(&error)
    }
}

impl From<DataDirError> for Error {
    /// A name the client chose that no file can be named is the client's to
    /// fix, and a workspace disk quota refusal is reported as quota exceeded;
    /// everything else the data folder reports is the server's own.
    fn from(error: DataDirError) -> Self {
        match error {
            DataDirError::Name(_) => Self::new(Code::BadRequest, error.to_string()),
            DataDirError::QuotaExceeded { .. } => Self::new(Code::QuotaExceeded, error.to_string()),
            _ => failed(&error),
        }
    }
}

impl From<ArchiveError> for Error {
    fn from(error: ArchiveError) -> Self {
        match error {
            ArchiveError::InvalidArchive
            | ArchiveError::UnsafePath
            | ArchiveError::TooManyEntries { .. }
            | ArchiveError::FileTooLarge { .. }
            | ArchiveError::ArchiveTooLarge { .. } => {
                Self::new(Code::BadRequest, error.to_string())
            }
            ArchiveError::Data(inside) => inside.into(),
            ArchiveError::Zip(_) | ArchiveError::Io { .. } => failed(&error),
        }
    }
}

impl From<SettingsError> for Error {
    fn from(error: SettingsError) -> Self {
        match error {
            SettingsError::Dir(inside) => inside.into(),
            _ => failed(&error),
        }
    }
}

impl From<PresetError> for Error {
    /// The name the client sent explains [`PresetError::Missing`],
    /// [`PresetError::Taken`] and [`PresetError::Same`], so their messages go
    /// out as they are.
    fn from(error: PresetError) -> Self {
        match error {
            PresetError::Missing(_) => Self::new(Code::NotFound, error.to_string()),
            PresetError::Taken(_) | PresetError::Same(_, _) => {
                Self::new(Code::BadRequest, error.to_string())
            }
            PresetError::Data(inside) => inside.into(),
            _ => failed(&error),
        }
    }
}

impl From<ChatError> for Error {
    fn from(error: ChatError) -> Self {
        match error {
            ChatError::Missing(_) => {
                Self::new(Code::NotFound, "no chat of that name for that card")
            }
            ChatError::NoMessage(_) | ChatError::NoBackup(_) => {
                Self::new(Code::NotFound, error.to_string())
            }
            ChatError::Integrity(_) | ChatError::Stale(_) => {
                Self::new(Code::Conflict, error.to_string())
            }
            ChatError::NoHeader(_)
            | ChatError::Taken(_)
            | ChatError::NoSwipe(_)
            | ChatError::NoGreeting(_)
            | ChatError::Import(_) => Self::new(Code::BadRequest, error.to_string()),
            ChatError::Data(inside) => inside.into(),
            ChatError::Io { .. } => failed(&error),
        }
    }
}

impl From<GroupError> for Error {
    /// The id or the chat name the client sent explains
    /// [`GroupError::Missing`] and [`GroupError::NotInGroup`], so their
    /// messages go out as they are. A group file that holds no group is the
    /// server's own to answer for.
    fn from(error: GroupError) -> Self {
        match error {
            GroupError::Missing(_) | GroupError::NotInGroup { .. } => {
                Self::new(Code::NotFound, error.to_string())
            }
            GroupError::Data(inside) => inside.into(),
            GroupError::Chat(inside) => inside.into(),
            GroupError::Unreadable(_) | GroupError::Io { .. } => failed(&error),
        }
    }
}

impl From<IndexError> for Error {
    fn from(error: IndexError) -> Self {
        match error {
            IndexError::Data(inside) => inside.into(),
            IndexError::VectorLimitExceeded { .. } => {
                Self::new(Code::QuotaExceeded, error.to_string())
            }
            _ => failed(&error),
        }
    }
}

impl From<WorldsError> for Error {
    fn from(error: WorldsError) -> Self {
        match error {
            WorldsError::Taken(name) => Self::new(
                Code::Conflict,
                format!("a lorebook named {name:?} already exists"),
            ),
            WorldsError::Io { ref source, .. } if source.kind() == std::io::ErrorKind::NotFound => {
                Self::new(Code::NotFound, "no lorebook of that name")
            }
            WorldsError::DataDir(inside) => inside.into(),
            _ => failed(&error),
        }
    }
}

impl From<CharacterError> for Error {
    fn from(error: CharacterError) -> Self {
        match error {
            CharacterError::Missing(_) => Self::new(Code::NotFound, error.to_string()),
            CharacterError::Given(_) | CharacterError::NoBook(_) => {
                Self::new(Code::BadRequest, error.to_string())
            }
            CharacterError::Data(inside) => inside.into(),
            CharacterError::Pictures(inside) => inside.into(),
            CharacterError::World(inside) => inside.into(),
            _ => failed(&error),
        }
    }
}

impl From<SpriteError> for Error {
    fn from(error: SpriteError) -> Self {
        match error {
            SpriteError::NoCard(_) | SpriteError::Missing { .. } => {
                Self::new(Code::NotFound, error.to_string())
            }
            SpriteError::TooLarge { .. }
            | SpriteError::PackTooLarge { .. }
            | SpriteError::NotAPicture
            | SpriteError::NotAPack(_)
            | SpriteError::EmptyPack => Self::new(Code::BadRequest, error.to_string()),
            SpriteError::Data(inside) => inside.into(),
            SpriteError::Io { .. } => failed(&error),
        }
    }
}

impl From<AlbumError> for Error {
    fn from(error: AlbumError) -> Self {
        match error {
            AlbumError::Missing(_) => Self::new(Code::NotFound, error.to_string()),
            AlbumError::Taken(_) => Self::new(Code::Conflict, error.to_string()),
            AlbumError::NotPicture(_) => Self::new(Code::BadRequest, error.to_string()),
            AlbumError::Data(inside) => inside.into(),
            AlbumError::Io { .. } => failed(&error),
        }
    }
}

impl From<PictureError> for Error {
    /// A picture is only ever made from one the client sent.
    fn from(error: PictureError) -> Self {
        Self::new(Code::BadRequest, error.to_string())
    }
}

impl From<SiteError> for Error {
    fn from(error: SiteError) -> Self {
        let code = match error {
            SiteError::Upstream { .. } => Code::Upstream,
            SiteError::TooLarge { .. } => Code::PayloadTooLarge,
            SiteError::NotUrl(_) | SiteError::Refused(_) | SiteError::NoCharacter(_) => {
                Code::BadRequest
            }
        };
        Self::new(code, error.to_string())
    }
}

impl From<StatsError> for Error {
    fn from(error: StatsError) -> Self {
        match error {
            StatsError::Data(inside) => inside.into(),
            StatsError::Io { .. } => failed(&error),
        }
    }
}

impl From<ProviderError> for Error {
    /// A key nobody has set yet and a model nothing names are both the
    /// request's to fix, by setting a key or naming a model, and the message
    /// says which. Everything else came from the provider, which has the key
    /// taken out of it already.
    fn from(error: ProviderError) -> Self {
        match error {
            ProviderError::NoKey { .. }
            | ProviderError::NoProviderKey { .. }
            | ProviderError::NoModel
            | ProviderError::Blocked(_) => Self::new(Code::BadRequest, error.to_string()),
            _ => Self::new(Code::Upstream, error.to_string()),
        }
    }
}

/// The body of every failed answer, whatever the route and whatever went
/// wrong: `{"error":{"code":"not_found","message":"..."}}`.
#[derive(Debug, Serialize, ToSchema)]
pub struct Failure {
    error: Error,
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        (self.code.status(), axum::Json(Failure { error: self })).into_response()
    }
}

/// [`axum::Json`], with [`Error`] for a body the server cannot read. A route
/// takes its body through this, so a bad body answers in the one shape every
/// other failure answers in.
pub struct Json<T>(pub T);

impl<T, S> FromRequest<S> for Json<T>
where
    T: DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = Error;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        axum::Json::from_request(request, state)
            .await
            .map(|axum::Json(value)| Self(value))
            .map_err(|refused| {
                let code = if refused.status() == StatusCode::PAYLOAD_TOO_LARGE {
                    Code::PayloadTooLarge
                } else {
                    Code::BadRequest
                };
                Error::new(code, refused.body_text())
            })
    }
}
