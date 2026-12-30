//! The conversation with the assistant, kept on the server so that it outlives
//! the page and every device the user opens shows the same one.
//!
//! Each optional `scope` (such as a character, chat, group, or lorebook) has
//! its own file under `user/assistant/scopes/`, while omitting `scope` keeps
//! the default `user/assistant/conversation.json` file.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use axum::extract::{Query, State};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use utoipa::{IntoParams, ToSchema};

use crate::api::error::{Code, Error, Failure, Json};
use crate::api::state::Shared;
use crate::store::chats::Revision;
use crate::store::data_dir::changes::Change;
use crate::store::data_dir::{DataDir, Kind};

/// The largest conversation the server keeps, in bytes of JSON.
pub(super) const LARGEST: usize = 8 * 1024 * 1024;

fn path_lock(path: &Path) -> Arc<Mutex<()>> {
    static LOCKS: LazyLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> = LazyLock::new(Mutex::default);
    let mut locks = LOCKS.lock().unwrap_or_else(PoisonError::into_inner);
    Arc::clone(locks.entry(path.to_path_buf()).or_default())
}

/// Optional conversation scope query parameter.
#[derive(Debug, Default, Deserialize, IntoParams)]
#[serde(default)]
#[into_params(parameter_in = Query)]
pub struct Scope {
    /// Logical scope key (e.g. `card:Bea`, `card:Bea|chat:Dock`, `world:Harbour`).
    /// Omitted or empty selects the default global conversation.
    pub scope: Option<String>,
}

/// The conversation as it was saved last.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = assistant::Conversation)]
pub struct Conversation {
    /// The turns as the page wrote them, oldest first. The server keeps
    /// them as they are; empty before anything was saved.
    #[schema(value_type = Vec<Value>)]
    pub turns: Vec<Value>,
    /// What the next save names as `base`; empty before anything was saved.
    pub revision: String,
}

/// A conversation to save over the one of revision `base`.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = assistant::Saved)]
#[serde(deny_unknown_fields)]
pub struct Saved {
    #[schema(value_type = Vec<Value>)]
    pub turns: Vec<Value>,
    /// The revision the page read last, empty when it read none.
    pub base: String,
}

fn scope_file(data: &DataDir, scope: Option<&str>) -> Result<PathBuf, Error> {
    let trimmed = scope.map(str::trim).filter(|value| !value.is_empty());
    let path = match trimmed {
        None => data.file(Kind::User, &["assistant", "conversation.json"])?,
        Some(key) => {
            let hash = Sha256::digest(key.as_bytes());
            let hex: String = hash.iter().take(12).map(|b| format!("{b:02x}")).collect();
            let file = format!("{hex}.json");
            data.file(Kind::User, &["assistant", "scopes", &file])?
        }
    };
    Ok(path)
}

fn read_bytes(path: &Path) -> Result<Option<Vec<u8>>, Error> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(failed) if failed.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(failed) => Err(Error::new(Code::Internal, failed.to_string())),
    }
}

fn stored(data: &DataDir, scope: Option<&str>) -> Result<(Vec<Value>, String), Error> {
    let path = scope_file(data, scope)?;
    let Some(bytes) = read_bytes(&path)? else {
        return Ok((Vec::new(), String::new()));
    };
    let turns = serde_json::from_slice(&bytes).map_err(|broken| {
        Error::new(
            Code::Internal,
            format!("the saved conversation is no JSON: {broken}"),
        )
    })?;
    Ok((turns, Revision::of(&bytes).to_string()))
}

/// The conversation as it was saved last.
#[utoipa::path(
    get,
    path = "/assistant/conversation",
    operation_id = "readAssistantConversation",
    tag = "assistant",
    params(Scope),
    responses((status = OK, description = "The conversation.", body = Conversation)),
)]
pub(super) async fn read(
    State(shared): State<Shared>,
    Query(scope): Query<Scope>,
) -> Result<axum::Json<Conversation>, Error> {
    let data = shared.data().clone();
    let (turns, revision) =
        tokio::task::spawn_blocking(move || stored(&data, scope.scope.as_deref()))
            .await
            .map_err(|_| {
                Error::new(Code::Internal, "the server failed to read the conversation")
            })??;
    Ok(axum::Json(Conversation { turns, revision }))
}

/// Saves the conversation, unless another device saved one since the page
/// read `base`: then it answers 409, and the page reads the newer one.
#[utoipa::path(
    put,
    path = "/assistant/conversation",
    operation_id = "saveAssistantConversation",
    tag = "assistant",
    params(Scope),
    request_body = Saved,
    responses(
        (status = OK, description = "The conversation as saved.", body = Conversation),
        (status = CONFLICT, description = "Another save came first.", body = Failure),
    ),
)]
pub(super) async fn save(
    State(shared): State<Shared>,
    Query(scope): Query<Scope>,
    Json(saved): Json<Saved>,
) -> Result<axum::Json<Conversation>, Error> {
    let bytes = serde_json::to_vec(&saved.turns)
        .map_err(|failed| Error::new(Code::Internal, failed.to_string()))?;
    if bytes.len() > LARGEST {
        return Err(Error::new(
            Code::BadRequest,
            "the conversation is too long to keep: start a new one",
        ));
    }
    let data = shared.data().clone();
    let base = saved.base;
    let revision = tokio::task::spawn_blocking(move || -> Result<String, Error> {
        let path = scope_file(&data, scope.scope.as_deref())?;
        let lock = path_lock(&path);
        let _one = lock.lock().unwrap_or_else(PoisonError::into_inner);
        let held = read_bytes(&path)?
            .map(|existing| Revision::of(&existing).to_string())
            .unwrap_or_default();
        if held != base {
            return Err(Error::new(
                Code::Conflict,
                "another device saved the conversation since",
            ));
        }
        data.write(&path, &mut bytes.as_slice())?;
        Ok(Revision::of(&bytes).to_string())
    })
    .await
    .map_err(|_| Error::new(Code::Internal, "the server failed to save the conversation"))??;
    shared.changes().announce(Change::Assistant);
    Ok(axum::Json(Conversation {
        turns: saved.turns,
        revision,
    }))
}
