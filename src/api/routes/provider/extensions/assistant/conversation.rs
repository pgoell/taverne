//! The conversation with the assistant, kept on the server so that it outlives
//! the page and every device the user opens shows the same one.

use std::fs;
use std::io;
use std::sync::Mutex;

use axum::extract::State;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;

use crate::api::error::{Code, Error, Failure, Json};
use crate::api::state::Shared;
use crate::store::chats::Revision;
use crate::store::data_dir::Kind;
use crate::store::data_dir::changes::Change;

/// The largest conversation the server keeps, in bytes of JSON.
pub(super) const LARGEST: usize = 8 * 1024 * 1024;

/// Saves are made one at a time, so that two devices saving at once cannot
/// both pass the revision check.
static SAVING: Mutex<()> = Mutex::new(());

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

fn stored(shared: &Shared) -> Result<(Vec<Value>, String), Error> {
    let path = shared
        .data()
        .file(Kind::User, &["assistant", "conversation.json"])?;
    match fs::read(&path) {
        Ok(bytes) => {
            let turns = serde_json::from_slice(&bytes).map_err(|broken| {
                Error::new(
                    Code::Internal,
                    format!("the saved conversation is no JSON: {broken}"),
                )
            })?;
            Ok((turns, Revision::of(&bytes).to_string()))
        }
        Err(failed) if failed.kind() == io::ErrorKind::NotFound => Ok((Vec::new(), String::new())),
        Err(failed) => Err(Error::new(Code::Internal, failed.to_string())),
    }
}

/// The conversation as it was saved last.
#[utoipa::path(
    get,
    path = "/assistant/conversation",
    operation_id = "readAssistantConversation",
    tag = "assistant",
    responses((status = OK, description = "The conversation.", body = Conversation)),
)]
pub(super) async fn read(State(shared): State<Shared>) -> Result<axum::Json<Conversation>, Error> {
    let (turns, revision) = stored(&shared)?;
    Ok(axum::Json(Conversation { turns, revision }))
}

/// Saves the conversation, unless another device saved one since the page
/// read `base`: then it answers 409, and the page reads the newer one.
#[utoipa::path(
    put,
    path = "/assistant/conversation",
    operation_id = "saveAssistantConversation",
    tag = "assistant",
    request_body = Saved,
    responses(
        (status = OK, description = "The conversation as saved.", body = Conversation),
        (status = CONFLICT, description = "Another save came first.", body = Failure),
    ),
)]
pub(super) async fn save(
    State(shared): State<Shared>,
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
    let revision = {
        let _one = SAVING
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let (_, held) = stored(&shared)?;
        if held != saved.base {
            return Err(Error::new(
                Code::Conflict,
                "another device saved the conversation since",
            ));
        }
        let data = shared.data();
        let path = data.file(Kind::User, &["assistant", "conversation.json"])?;
        data.write(&path, &mut bytes.as_slice())?;
        Revision::of(&bytes).to_string()
    };
    shared.changes().announce(Change::Assistant);
    Ok(axum::Json(Conversation {
        turns: saved.turns,
        revision,
    }))
}
