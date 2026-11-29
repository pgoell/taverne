use std::path::{Path, PathBuf};

use axum::body::Body;
use axum::extract::Request;
use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};
use tower_http::services::{ServeDir, ServeFile};

use crate::api::error::{Code, Error};

const INDEX: &str = "index.html";

/// The folder holds no built frontend.
#[derive(Debug, thiserror::Error)]
#[error("no {INDEX} in {}: build the frontend with `mise run fe:build` and name frontend/dist", .0.display())]
pub struct PagesError(PathBuf);

/// The built frontend, the folder `mise run fe:build` writes, served beside
/// the API.
///
/// A path that names a file in the folder answers that file. Any other path
/// answers `index.html`, because the frontend routes by path in the browser:
/// `/chat/Ada` is a page of the app and no file. Every answer tells the
/// browser to ask again before it reuses its copy, so a new release shows on
/// the next load.
#[derive(Clone, Debug)]
pub struct Pages {
    files: ServeDir<ServeFile>,
}

impl Pages {
    /// The pages in `folder`, which has to hold an `index.html`.
    pub fn open(folder: &Path) -> Result<Self, PagesError> {
        let index = folder.join(INDEX);
        if !index.is_file() {
            return Err(PagesError(folder.to_owned()));
        }
        Ok(Self {
            files: ServeDir::new(folder).fallback(ServeFile::new(index)),
        })
    }

    pub(crate) async fn answer(mut self, request: Request) -> Response {
        match self.files.try_call(request).await {
            Ok(answer) => {
                let mut answer = answer.map(Body::new);
                answer
                    .headers_mut()
                    .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
                answer
            }
            Err(_) => {
                Error::new(Code::Internal, "the server failed to read a page").into_response()
            }
        }
    }
}
