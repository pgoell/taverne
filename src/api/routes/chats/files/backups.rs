use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use super::{CARD, Named, now};
use crate::api::error::{Error, Failure, Json};
use crate::api::routes::chats::answer::Rendered;
use crate::api::state::Shared;
use crate::store::chats::BackupEntry;

/// One chat backup kept on disk for a character.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = chats::Backup)]
pub struct Backup {
    /// The backup's file name in `backups/`.
    pub name: String,
    /// The `YYYYMMDD-HHMMSS` timestamp from the file name, when present.
    pub stamp: Option<String>,
    /// The file's length in bytes.
    pub size: u64,
}

impl From<BackupEntry> for Backup {
    fn from(entry: BackupEntry) -> Self {
        Self {
            name: entry.name,
            stamp: entry.stamp,
            size: entry.size,
        }
    }
}

/// Optional name for the restored chat.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[schema(as = chats::Restored)]
pub struct Restored {
    /// The chat name to restore under; defaults to `<card> - Restored <timestamp>`.
    #[serde(default)]
    pub name: Option<String>,
}

const BACKUP: &str = "The backup's file name under `backups/`.";

/// Lists every backup kept for a character, newest first.
#[utoipa::path(
    get,
    path = "/characters/{card}/backups",
    operation_id = "listBackups",
    tag = "chats",
    params(("card" = String, Path, description = CARD)),
    responses((status = OK, description = "The character's chat backups.", body = [Backup])),
)]
async fn list(
    State(shared): State<Shared>,
    Path(card): Path<String>,
) -> Result<Rendered<Vec<Backup>>, Error> {
    let found = shared
        .chats()
        .backups(&card)?
        .into_iter()
        .map(Backup::from)
        .collect();
    Ok(Rendered(StatusCode::OK, found))
}

/// Restores a character backup as a new chat, leaving existing chats as they are.
#[utoipa::path(
    post,
    path = "/characters/{card}/backups/{backup}/restore",
    operation_id = "restoreBackup",
    tag = "chats",
    params(
        ("card" = String, Path, description = CARD),
        ("backup" = String, Path, description = BACKUP),
    ),
    request_body = Restored,
    responses(
        (status = CREATED, description = "The backup is restored as a new chat.", body = Named),
        (status = NOT_FOUND, description = "No such backup for that character.", body = Failure),
    ),
)]
async fn restore(
    State(shared): State<Shared>,
    Path((card, backup)): Path<(String, String)>,
    Json(restored): Json<Restored>,
) -> Result<Rendered<Named>, Error> {
    let (name, revision) =
        shared
            .chats()
            .restore_backup(&card, &backup, restored.name.as_deref(), now())?;
    Ok(Rendered(
        StatusCode::CREATED,
        Named {
            name,
            revision: revision.to_string(),
        },
    ))
}

/// The routes that inspect and restore chat backups.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(list))
        .routes(routes!(restore))
}
