use axum::extract::{FromRequest, Request};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use serde::de::DeserializeOwned;
use utoipa::ToSchema;

/// What kind of failure an answer reports. A client branches on the code, and
/// the status of the answer follows from it.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Code {
    /// The request itself was not something the server could act on.
    BadRequest,
    /// No route answers there, or what the route named is not there.
    NotFound,
    /// The server failed at its own job, and nothing the client sent explains
    /// it.
    Internal,
}

impl Code {
    fn status(self) -> StatusCode {
        match self {
            Self::BadRequest => StatusCode::BAD_REQUEST,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::Internal => StatusCode::INTERNAL_SERVER_ERROR,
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
            .map_err(|refused| Error::new(Code::BadRequest, refused.body_text()))
    }
}
