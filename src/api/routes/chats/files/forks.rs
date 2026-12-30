use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::{Code, Error, Failure, Json};
use crate::api::routes::chats::answer::Rendered;
use crate::api::routes::chats::{CARD, CHAT, now};
use crate::api::state::Shared;
use crate::format::import::{Names, Source};
use crate::store::characters::Characters;
use crate::store::chats::{At, Fork, Forked, Revision};
use crate::store::settings::personas;

/// Where to branch a chat.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = chats::Branched)]
pub struct Branched {
    /// The revision the chat was last read at.
    pub revision: String,
    /// The swipe the branch's last message shows; the one it shows now when
    /// left out.
    #[serde(default)]
    pub swipe: Option<usize>,
}

/// What to call a checkpoint.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = chats::Checkpointed)]
pub struct Checkpointed {
    /// The revision the chat was last read at.
    pub revision: String,
    /// The checkpoint's name; `<chat> - Checkpoint #<n>` when left out or
    /// empty.
    #[serde(default)]
    pub name: Option<String>,
}

/// The new chat, and the chat it was made from, which now links to it.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = chats::Copied)]
pub struct Copied {
    /// The new chat's name.
    pub name: String,
    /// The new chat's revision.
    pub revision: String,
    /// The revision of the chat it was made from, which its next change
    /// sends.
    pub parent_revision: String,
}

impl From<Forked> for Copied {
    fn from(forked: Forked) -> Self {
        Self {
            name: forked.name,
            revision: forked.revision.to_string(),
            parent_revision: forked.parent.to_string(),
        }
    }
}

/// The chats an import made.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = chats::Imported)]
pub struct Imported {
    /// Their names, in the order the file holds them.
    pub names: Vec<String>,
}

/// The largest chat file an import may carry: the `500mb` SillyTavern's
/// server lets a request body reach
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/server.js#L269>).
const LARGEST_IMPORT: usize = 500 * 1024 * 1024;

const INDEX: &str = "The index of the message the copy ends on.";

/// Copies a chat up to a message into a new chat, as SillyTavern branches.
///
/// The branch is named `<chat> - Branch #<n>`, and its `chat_metadata`
/// names the chat it came from as `main_chat`. The message gets the
/// branch's name last in its `extra.branches`.
#[utoipa::path(
    post,
    path = "/characters/{card}/chats/{chat}/messages/{index}/branches",
    operation_id = "branchChat",
    tag = "chats",
    params(
        ("card" = String, Path, description = CARD),
        ("chat" = String, Path, description = CHAT),
        ("index" = usize, Path, description = INDEX),
    ),
    request_body = Branched,
    responses(
        (status = CREATED, description = "The branch is made.", body = Copied),
        (status = BAD_REQUEST, description = "No such swipe.", body = Failure),
        (status = NOT_FOUND, description = "No such chat or message.", body = Failure),
        (status = CONFLICT, description = "The chat changed since that revision.", body = Failure),
    ),
)]
async fn branch(
    State(shared): State<Shared>,
    Path((card, chat, index)): Path<(String, String, usize)>,
    Json(branched): Json<Branched>,
) -> Result<Rendered<Copied>, Error> {
    let seen = Revision::new(branched.revision);
    let at = At {
        chat: &chat,
        seen: &seen,
        message: index,
    };
    let fork = Fork::Branch {
        swipe: branched.swipe,
    };
    let forked = shared.chats().fork(card.as_str(), at, fork, now())?;
    Ok(Rendered(StatusCode::CREATED, forked.into()))
}

/// Copies a chat up to a message into a named checkpoint.
///
/// The checkpoint's `chat_metadata` names the chat it came from as
/// `main_chat`, and the message names the checkpoint in its
/// `extra.bookmark_link`, in place of an older one.
#[utoipa::path(
    post,
    path = "/characters/{card}/chats/{chat}/messages/{index}/checkpoint",
    operation_id = "checkpointChat",
    tag = "chats",
    params(
        ("card" = String, Path, description = CARD),
        ("chat" = String, Path, description = CHAT),
        ("index" = usize, Path, description = INDEX),
    ),
    request_body = Checkpointed,
    responses(
        (status = CREATED, description = "The checkpoint is made.", body = Copied),
        (status = BAD_REQUEST, description = "The name is taken.", body = Failure),
        (status = NOT_FOUND, description = "No such chat or message.", body = Failure),
        (status = CONFLICT, description = "The chat changed since that revision.", body = Failure),
    ),
)]
async fn checkpoint(
    State(shared): State<Shared>,
    Path((card, chat, index)): Path<(String, String, usize)>,
    Json(checkpointed): Json<Checkpointed>,
) -> Result<Rendered<Copied>, Error> {
    let seen = Revision::new(checkpointed.revision);
    let at = At {
        chat: &chat,
        seen: &seen,
        message: index,
    };
    let name = checkpointed.name.as_deref().filter(|name| !name.is_empty());
    let forked = shared
        .chats()
        .fork(card.as_str(), at, Fork::Checkpoint { name }, now())?;
    Ok(Rendered(StatusCode::CREATED, forked.into()))
}

/// Imports a chat file as new chats of a card.
///
/// An `application/jsonl` body is a SillyTavern chat, or a Chub one; an
/// `application/json` body is a chat from text-generation-webui, Agnai,
/// CAI Tools, KoboldAI Lite or RisuAI. Each chat is named
/// `<card's name> - <date> imported`, and a message the file names no
/// speaker for goes under the character's nickname, else the card's name, or
/// under the user's name.
#[utoipa::path(
    post,
    path = "/characters/{card}/imports",
    operation_id = "importChat",
    tag = "chats",
    params(("card" = String, Path, description = CARD)),
    request_body(content(
        (String = "application/jsonl"),
        (String = "application/json"),
    )),
    responses(
        (status = CREATED, description = "The chats are imported.", body = Imported),
        (status = BAD_REQUEST, description = "The file is no chat SillyTavern imports.", body = Failure),
        (status = NOT_FOUND, description = "No such card.", body = Failure),
    ),
)]
async fn import(
    State(shared): State<Shared>,
    Path(card): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Rendered<Imported>, Error> {
    let kind = headers
        .get(header::CONTENT_TYPE)
        .and_then(|kind| kind.to_str().ok())
        .unwrap_or_default();
    let source =
        if kind.starts_with("application/jsonl") || kind.starts_with("application/x-ndjson") {
            Source::Jsonl
        } else if kind.starts_with("application/json") {
            Source::Json
        } else {
            return Err(Error::new(
                Code::BadRequest,
                "send the chat as application/jsonl or application/json",
            ));
        };
    let names = tokio::task::spawn_blocking(move || -> Result<Vec<String>, Error> {
        let found = Characters::new(shared.data().clone()).read(&card)?;
        let user = personas::user_name(shared.data())?;
        let names = Names {
            user: &user,
            character: found.card.chat_name(),
        };
        let text = String::from_utf8_lossy(&body);
        Ok(shared
            .chats()
            .import(&card, &found.card.name, &text, source, names, now())?)
    })
    .await??;
    Ok(Rendered(StatusCode::CREATED, Imported { names }))
}

/// The routes that make a chat out of another chat or a file.
pub fn routes(max_upload: Option<usize>) -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(branch))
        .routes(routes!(checkpoint))
        .merge(
            OpenApiRouter::new()
                .routes(routes!(import))
                .layer(crate::api::guard::body_limit(LARGEST_IMPORT, max_upload)),
        )
}
