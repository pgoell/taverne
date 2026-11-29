use axum::extract::{FromRequestParts, Query};
use axum::http::request::Parts;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::api::error::{Code, Error};
use crate::format::chat;

/// An answer that carries chat text, written through [`chat::render`], so a
/// lone surrogate escape a chat holds reaches the client as the escape
/// SillyTavern wrote rather than as the private character taverne reads it
/// into.
pub struct Rendered<T>(pub StatusCode, pub T);

impl<T: Serialize> IntoResponse for Rendered<T> {
    fn into_response(self) -> Response {
        match serde_json::to_value(&self.1) {
            Ok(value) => (
                self.0,
                [(header::CONTENT_TYPE, "application/json")],
                chat::render(&[value]),
            )
                .into_response(),
            Err(_) => Error::new(Code::Internal, "the answer did not serialize").into_response(),
        }
    }
}

/// [`axum::extract::Query`], with [`Error`] for a query the server cannot
/// read, so it answers in the one shape every other failure answers in.
pub struct Asked<T>(pub T);

impl<T, S> FromRequestParts<S> for Asked<T>
where
    T: DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        Query::from_request_parts(parts, state)
            .await
            .map(|Query(value)| Self(value))
            .map_err(|refused| Error::new(Code::BadRequest, refused.body_text()))
    }
}
