use std::path::{Path, PathBuf};

use axum::body::Body;
use axum::extract::Request;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use tower_http::services::{ServeDir, ServeFile};

use crate::api::error::{Code, Error};

const INDEX: &str = "index.html";
const HASHED: &str = "assets/";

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
/// the next load, but for those under `assets/`: Vite names each of those by
/// a hash of its bytes, so a URL there never changes what it answers.
#[derive(Clone, Debug)]
pub struct Pages {
    files: ServeDir<ServeFile>,
    hashed: PathBuf,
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
            hashed: folder.join(HASHED),
        })
    }

    pub(crate) async fn answer(mut self, request: Request) -> Response {
        let hashed = self.is_hashed(request.uri().path());
        match self.files.try_call(request).await {
            Ok(answer) => {
                let mut answer = answer.map(Body::new);
                let kept =
                    answer.status().is_success() || answer.status() == StatusCode::NOT_MODIFIED;
                let keep = if hashed && kept {
                    "public, max-age=31536000, immutable"
                } else {
                    "no-cache"
                };
                answer
                    .headers_mut()
                    .insert(header::CACHE_CONTROL, HeaderValue::from_static(keep));
                answer
            }
            Err(_) => {
                Error::new(Code::Internal, "the server failed to read a page").into_response()
            }
        }
    }

    /// Whether `path` names a file of the build's `assets/` folder itself, and
    /// not a missing one that the fallback answers with `index.html`.
    fn is_hashed(&self, path: &str) -> bool {
        path.strip_prefix('/')
            .and_then(|path| path.strip_prefix(HASHED))
            .is_some_and(|name| {
                !name.is_empty()
                    && !name.contains(['/', '\\', '%'])
                    && name != ".."
                    && self.hashed.join(name).is_file()
            })
    }
}
