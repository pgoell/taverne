use axum::body::Bytes;
use axum::extract::State;
use axum::http::header;
use axum::response::{IntoResponse, Response};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::{Code, Error, Failure};
use crate::api::guard;
use crate::api::state::Shared;
use crate::store::data_dir::archive::{ArchiveError, ImportReport, export_zip, import_zip};
use crate::store::data_dir::changes::Change;

/// Maximum raw `.zip` upload accepted by `POST /api/workspace/import` (256 MiB).
const LARGEST_UPLOAD: usize = 256 * 1024 * 1024;

/// Exports the SillyTavern user workspace (`default-user/`) as a portable
/// `.zip` archive (GDPR Art. 20 data portability).
///
/// Excludes `secrets.json`, `_taverne/` SQLite caches, hidden dotfiles, temp
/// files, and symlinks so the archive is safe to download and drop directly
/// into another SillyTavern or Taverne installation.
#[utoipa::path(
    get,
    path = "/workspace/export",
    operation_id = "exportWorkspace",
    tag = "server",
    responses(
        (status = OK, description = "Portable SillyTavern workspace `.zip` archive.", body = Vec<u8>, content_type = "application/zip"),
        (status = BAD_REQUEST, description = "The workspace exceeds the archive size limit.", body = Failure),
        (status = INTERNAL_SERVER_ERROR, description = "The server failed to package the workspace.", body = Failure),
    ),
)]
async fn export(State(shared): State<Shared>) -> Result<Response, Error> {
    let data = shared.data().clone();
    let archive = tokio::task::spawn_blocking(move || export_zip(&data))
        .await
        .map_err(|_| Error::new(Code::Internal, "the server failed to export the workspace"))??;
    Ok((
        [
            (header::CONTENT_TYPE, "application/zip"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"taverne-workspace.zip\"",
            ),
            (header::CACHE_CONTROL, "no-store"),
        ],
        archive,
    )
        .into_response())
}

/// Imports a SillyTavern `.zip` workspace backup into `default-user/`.
///
/// Accepts both `default-user/<kind>/...` and root-level `<kind>/...` layouts.
/// Rejects path traversal and archives exceeding entry or uncompressed size
/// limits, and always skips `secrets.json`, `_taverne/`, hidden dotfiles,
/// macOS resource forks, and symlinks. Announces a `resync` event so connected
/// clients reload immediately.
#[utoipa::path(
    post,
    path = "/workspace/import",
    operation_id = "importWorkspace",
    tag = "server",
    request_body(content = Vec<u8>, content_type = "application/zip"),
    responses(
        (status = OK, description = "Summary of imported and skipped archive entries.", body = ImportReport),
        (status = BAD_REQUEST, description = "The body is not a valid or safe workspace `.zip` archive.", body = Failure),
    ),
)]
async fn import(
    State(shared): State<Shared>,
    body: Bytes,
) -> Result<axum::Json<ImportReport>, Error> {
    let data = shared.data().clone();
    let imported = tokio::task::spawn_blocking(move || import_zip(&data, &body))
        .await
        .map_err(|_| Error::new(Code::Internal, "the server failed to import the workspace"))?;
    if matches!(imported, Ok(_) | Err(ArchiveError::HalfPlaced(_))) {
        shared.changes().announce(Change::Resync);
    }
    Ok(axum::Json(imported?))
}

/// Workspace backup export and import routes.
pub fn routes(max_upload: Option<usize>) -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(export))
        .routes(routes!(import))
        .layer(guard::body_limit(LARGEST_UPLOAD, max_upload))
}
