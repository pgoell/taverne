mod backups;
mod forks;

use axum::extract::{Path, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use super::answer::{Asked, Rendered};
use super::messages::filling::{Filling, Place};
use super::metadata::{Note, note_of};
use super::{CARD, CHAT, now};
use crate::api::error::{Code, Error, Failure, Json};
use crate::api::state::Shared;
use crate::extensions::script::quick_replies::triggers;
use crate::store::characters::Characters;
use crate::store::chats::{ChatInfo, Opened, Revision, Start, humanized};
use crate::store::index::{Hit, Owner, Recent};
use crate::store::settings::personas;

/// How many messages a page holds when the client names no number.
const PAGE: usize = 100;
/// The most messages one page holds.
const MOST: usize = 1000;
/// How many chats or hits a list holds when the client names no number.
const LISTED: usize = 50;

/// One chat, as a list shows it.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = chats::Summary)]
pub struct Summary {
    /// The file name without `.jsonl`, which every other route names the
    /// chat by.
    pub name: String,
    /// The file's length, as SillyTavern formats it: `1.21KB`.
    pub size: String,
    /// How many messages it holds.
    pub messages: usize,
    /// The text of the last message.
    pub last_message: String,
    /// When the last message was sent, in whichever form the file holds it.
    pub last_date: Value,
}

impl From<ChatInfo> for Summary {
    fn from(info: ChatInfo) -> Self {
        Self {
            name: info.file_id,
            size: info.file_size,
            messages: info.chat_items,
            last_message: info.mes,
            last_date: info.last_mes,
        }
    }
}

/// One chat of any card.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = chats::RecentChat)]
pub struct RecentChat {
    /// The card's file name without `.png`.
    pub card: String,
    #[serde(flatten)]
    pub chat: Summary,
}

/// A message that matched a search.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = chats::Found)]
pub struct Found {
    /// The card whose chat it is, for a character's chat.
    pub card: Option<String>,
    /// The id of the group whose chat it is, for a group chat.
    pub group: Option<String>,
    pub chat: String,
    /// The message's index in the chat, as the message routes take it.
    pub message: usize,
    pub text: String,
}

/// How many to list.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct Many {
    /// At most this many; 50 when left out.
    pub limit: Option<usize>,
}

/// What to search for.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct Search {
    /// Words every hit holds, whole, without regard to case or accents.
    pub q: String,
    /// At most this many; 50 when left out.
    pub limit: Option<usize>,
    /// Optional character card stem to restrict search to (mutually exclusive with `group`).
    pub card: Option<String>,
    /// Optional group id to restrict search to (mutually exclusive with `card`).
    pub group: Option<String>,
    /// Optional chat name to restrict search to (requires `card` or `group`).
    pub chat: Option<String>,
}

/// How to start a chat.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[schema(as = chats::Started)]
pub struct Started {
    /// Which greeting opens the chat: 0 for the card's first message, then
    /// the alternate greetings in order. An empty first message is not one.
    #[serde(default)]
    pub greeting: usize,
    /// The chat's file name without `.jsonl`, less what no file name can
    /// hold; SillyTavern's `<character> - <date>` when left out.
    #[serde(default)]
    pub name: Option<String>,
}

/// A chat and the revision a change to it names.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = chats::Named)]
pub struct Named {
    pub name: String,
    pub revision: String,
}

/// Which page of a chat to read.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct Paging {
    /// The page ends before this message index; the chat's end when left out.
    pub before: Option<usize>,
    /// At most this many messages, up to 1000; 100 when left out.
    pub limit: Option<usize>,
}

/// One page of a chat.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = chats::Page)]
pub struct Page {
    /// What every change to the chat sends back, so that a change made
    /// against an older read is refused.
    pub revision: String,
    /// The chat's first line, `chat_metadata` and all, or nothing for a file
    /// that has none.
    pub header: Option<Value>,
    /// The author's note the chat is read with, so that a client shows the
    /// note in force without reading the settings for its defaults.
    pub note: Note,
    /// How many messages the whole chat holds.
    pub total: usize,
    /// The index of the page's first message.
    pub start: usize,
    /// The messages, every key as the file holds it.
    pub messages: Vec<Value>,
    /// Total USD billed across every message and swipe in this chat, when any
    /// cost is recorded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_cost: Option<f64>,
}

/// A new name for a chat.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = chats::Renamed)]
pub struct Renamed {
    pub name: String,
    pub revision: String,
}

/// Which revision a deletion is made against.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct Seen {
    /// The revision the chat was last read at.
    pub revision: String,
}

/// The form an export takes.
#[derive(Clone, Copy, Debug, Default, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
#[schema(as = chats::Form)]
pub enum Form {
    /// `<name>: <text>` per message, leaving out hidden ones.
    #[default]
    Txt,
    /// The chat as SillyTavern writes the file: one JSON object per line and
    /// no newline at the end, whatever line ends the file on disk has.
    Jsonl,
}

/// What to export as.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct Exported {
    /// `txt` when left out.
    #[serde(default)]
    #[param(inline)]
    pub format: Form,
}

/// Every chat of one card, sorted by name.
#[utoipa::path(
    get,
    path = "/characters/{card}/chats",
    operation_id = "listChats",
    tag = "chats",
    params(("card" = String, Path, description = CARD)),
    responses((status = OK, description = "The chats.", body = [Summary])),
)]
async fn list(
    State(shared): State<Shared>,
    Path(card): Path<String>,
) -> Result<Rendered<Vec<Summary>>, Error> {
    let found = tokio::task::spawn_blocking(move || -> Result<Vec<Summary>, Error> {
        Ok(shared
            .index()?
            .chats(&card)?
            .into_iter()
            .map(Summary::from)
            .collect())
    })
    .await
    .map_err(|_| Error::new(Code::Internal, "the server failed to list chats"))??;
    Ok(Rendered(StatusCode::OK, found))
}

/// The chats of every card, the one changed last first.
#[utoipa::path(
    get,
    path = "/chats/recent",
    operation_id = "recentChats",
    tag = "chats",
    params(Many),
    responses((status = OK, description = "The chats.", body = [RecentChat])),
)]
async fn recent(
    State(shared): State<Shared>,
    Asked(many): Asked<Many>,
) -> Result<Rendered<Vec<RecentChat>>, Error> {
    let limit = many.limit.unwrap_or(LISTED);
    let found = tokio::task::spawn_blocking(move || -> Result<Vec<RecentChat>, Error> {
        Ok(shared
            .index()?
            .recent(limit)?
            .into_iter()
            .map(|Recent { card, chat }| RecentChat {
                card,
                chat: chat.into(),
            })
            .collect())
    })
    .await
    .map_err(|_| Error::new(Code::Internal, "the server failed to list recent chats"))??;
    Ok(Rendered(StatusCode::OK, found))
}

/// The messages of every chat that hold every word searched for.
///
/// The chat changed last comes first, and its last message first.
#[utoipa::path(
    get,
    path = "/chats/search",
    operation_id = "searchChats",
    tag = "chats",
    params(Search),
    responses(
        (status = OK, description = "The messages found.", body = [Found]),
        (status = BAD_REQUEST, description = "Both card and group are given, or chat is given without either.", body = Failure),
    ),
)]
async fn search(
    State(shared): State<Shared>,
    Asked(asked): Asked<Search>,
) -> Result<Rendered<Vec<Found>>, Error> {
    let found = tokio::task::spawn_blocking(move || -> Result<Vec<Found>, Error> {
        let scope_owner = match (asked.card, asked.group) {
            (Some(_), Some(_)) => {
                return Err(Error::new(
                    Code::BadRequest,
                    "specify either card or group, not both",
                ));
            }
            (Some(card), None) => Some(Owner::Card(card)),
            (None, Some(group)) => Some(Owner::Group(group)),
            (None, None) => None,
        };
        if asked.chat.is_some() && scope_owner.is_none() {
            return Err(Error::new(
                Code::BadRequest,
                "chat search filter requires card or group",
            ));
        }
        let hits = shared.index()?.search_in(
            &asked.q,
            scope_owner.as_ref(),
            asked.chat.as_deref(),
            asked.limit.unwrap_or(LISTED),
        )?;
        Ok(hits
            .into_iter()
            .map(
                |Hit {
                     owner,
                     chat,
                     message,
                     text,
                 }| Found {
                    card: match &owner {
                        Owner::Card(card) => Some(card.clone()),
                        Owner::Group(_) => None,
                    },
                    group: match owner {
                        Owner::Group(group) => Some(group),
                        Owner::Card(_) => None,
                    },
                    chat,
                    message,
                    text,
                },
            )
            .collect())
    })
    .await
    .map_err(|_| Error::new(Code::Internal, "the server failed to search chats"))??;
    Ok(Rendered(StatusCode::OK, found))
}

/// Starts a chat with a card, on its first message or on one of its
/// alternate greetings.
///
/// The chat is written as SillyTavern starts one, with the user's default
/// persona's name. The greeting it opens on has its macros resolved, while
/// the other greetings among its swipes keep theirs until each is picked.
#[utoipa::path(
    post,
    path = "/characters/{card}/chats",
    operation_id = "createChat",
    tag = "chats",
    params(("card" = String, Path, description = CARD)),
    request_body = Started,
    responses(
        (status = CREATED, description = "The chat is started.", body = Named),
        (status = BAD_REQUEST, description = "No such greeting, or the name is taken.", body = Failure),
        (status = NOT_FOUND, description = "No such card.", body = Failure),
    ),
)]
async fn create(
    State(shared): State<Shared>,
    Path(card): Path<String>,
    Json(started): Json<Started>,
) -> Result<Rendered<Named>, Error> {
    let found = Characters::new(shared.data().clone()).read(&card)?;
    let user = personas::user_name(shared.data())?;
    let now = now();
    let name = started
        .name
        .unwrap_or_else(|| format!("{} - {}", found.card.name, humanized(now)));
    let mut fresh = Start {
        card: &found.card,
        user: &user,
        greeting: started.greeting,
        now,
    }
    .chat()?;
    Filling::new(&shared.settings()?, Some(&found.card), &fresh, &name).fill_greeting(&mut fresh);
    let (name, mut revision) = shared.chats().create(&card, &name, &fresh)?;
    triggers::new_chat(&shared, Some(&card), &name, &mut revision).await;
    Ok(Rendered(
        StatusCode::CREATED,
        Named {
            name,
            revision: revision.to_string(),
        },
    ))
}

/// One page of a chat, the newest messages when no page is named.
///
/// A long chat opens on its last page, and the client asks for the pages
/// before it as the user scrolls up. The character's first message shows with
/// its macros resolved, as SillyTavern shows it, also where the file still
/// holds them.
#[utoipa::path(
    get,
    path = "/characters/{card}/chats/{chat}",
    operation_id = "readChat",
    tag = "chats",
    params(("card" = String, Path, description = CARD), ("chat" = String, Path, description = CHAT), Paging),
    responses(
        (status = OK, description = "The page.", body = Page),
        (status = NOT_FOUND, description = "No such chat.", body = Failure),
    ),
)]
async fn read(
    State(shared): State<Shared>,
    Path((card, chat)): Path<(String, String)>,
    Asked(paging): Asked<Paging>,
) -> Result<Rendered<Page>, Error> {
    let page = tokio::task::spawn_blocking(move || -> Result<Page, Error> {
        let mut opened = shared.chats().open(card.as_str(), &chat)?;
        let characters = Characters::new(shared.data().clone());
        Filling::of_message(
            &shared.settings()?,
            &characters,
            Place::Card(&card),
            &opened.chat,
            &chat,
            0,
        )
        .fill_greeting(&mut opened.chat);
        let note = note_of(&shared, &opened)?;
        Ok(paged(&opened, &paging, note))
    })
    .await
    .map_err(|_| Error::new(Code::Internal, "the server failed to read a chat"))??;
    Ok(Rendered(StatusCode::OK, page))
}

/// The page of `opened` that `paging` asks for: the messages before
/// [`Paging::before`], the chat's end when it names none, and at most
/// [`Paging::limit`] of them.
pub(crate) fn paged(opened: &Opened, paging: &Paging, note: Note) -> Page {
    let lines = opened.chat.lines();
    let end = paging.before.unwrap_or(lines.len()).min(lines.len());
    let start = end.saturating_sub(paging.limit.unwrap_or(PAGE).min(MOST));
    Page {
        revision: opened.revision.to_string(),
        header: opened
            .chat
            .header()
            .map(|found| Value::Object(found.fields().clone())),
        note,
        total: lines.len(),
        start,
        messages: lines[start..end].to_vec(),
        total_cost: chat_cost(lines),
    }
}

/// Sums recorded USD costs across every message and non-active swipe in a chat.
fn chat_cost(lines: &[Value]) -> Option<f64> {
    let cost_of = |extra: &Value| {
        extra
            .get("usage")
            .and_then(|usage| usage.get("cost"))
            .and_then(Value::as_f64)
            .filter(|cost| cost.is_finite() && *cost >= 0.0)
    };
    let mut total = 0.0;
    let mut any = false;
    for line in lines {
        if let Some(cost) = line.get("extra").and_then(cost_of) {
            total += cost;
            any = true;
        }
        let shown = line
            .get("swipe_id")
            .and_then(Value::as_u64)
            .and_then(|id| usize::try_from(id).ok());
        if let Some(swipes) = line.get("swipe_info").and_then(Value::as_array) {
            for (index, info) in swipes.iter().enumerate() {
                if Some(index) == shown {
                    continue;
                }
                if let Some(cost) = info.get("extra").and_then(cost_of) {
                    total += cost;
                    any = true;
                }
            }
        }
    }
    any.then_some(total)
}

/// Renames a chat.
#[utoipa::path(
    put,
    path = "/characters/{card}/chats/{chat}/name",
    operation_id = "renameChat",
    tag = "chats",
    params(("card" = String, Path, description = CARD), ("chat" = String, Path, description = CHAT)),
    request_body = Renamed,
    responses(
        (status = OK, description = "The chat's new name, and its revision.", body = Named),
        (status = BAD_REQUEST, description = "The name is taken.", body = Failure),
        (status = NOT_FOUND, description = "No such chat.", body = Failure),
        (status = CONFLICT, description = "The chat changed since that revision.", body = Failure),
    ),
)]
async fn rename(
    State(shared): State<Shared>,
    Path((card, chat)): Path<(String, String)>,
    Json(renamed): Json<Renamed>,
) -> Result<Rendered<Named>, Error> {
    let name = shared.chats().rename_seen(
        card.as_str(),
        &chat,
        &renamed.name,
        &Revision::new(renamed.revision.clone()),
    )?;
    Ok(Rendered(
        StatusCode::OK,
        Named {
            name,
            revision: renamed.revision,
        },
    ))
}

/// Deletes a chat.
#[utoipa::path(
    delete,
    path = "/characters/{card}/chats/{chat}",
    operation_id = "deleteChat",
    tag = "chats",
    params(("card" = String, Path, description = CARD), ("chat" = String, Path, description = CHAT), Seen),
    responses(
        (status = NO_CONTENT, description = "The chat is gone."),
        (status = NOT_FOUND, description = "No such chat.", body = Failure),
        (status = CONFLICT, description = "The chat changed since that revision.", body = Failure),
    ),
)]
async fn delete(
    State(shared): State<Shared>,
    Path((card, chat)): Path<(String, String)>,
    Asked(seen): Asked<Seen>,
) -> Result<StatusCode, Error> {
    shared
        .chats()
        .delete_seen(card.as_str(), &chat, &Revision::new(seen.revision))?;
    Ok(StatusCode::NO_CONTENT)
}

/// A chat as a file to download: plain text, or the `.jsonl` file itself.
#[utoipa::path(
    get,
    path = "/characters/{card}/chats/{chat}/export",
    operation_id = "exportChat",
    tag = "chats",
    params(("card" = String, Path, description = CARD), ("chat" = String, Path, description = CHAT), Exported),
    responses(
        (status = OK, description = "The chat as a file.", content((String = "text/plain"), (String = "application/jsonl"))),
        (status = NOT_FOUND, description = "No such chat.", body = Failure),
    ),
)]
async fn export(
    State(shared): State<Shared>,
    Path((card, chat)): Path<(String, String)>,
    Asked(exported): Asked<Exported>,
) -> Result<Response, Error> {
    let (kind, extension, body) = match exported.format {
        Form::Txt => (
            "text/plain; charset=utf-8",
            "txt",
            shared.chats().export(card.as_str(), &chat)?,
        ),
        Form::Jsonl => (
            "application/jsonl",
            "jsonl",
            shared.chats().read(card.as_str(), &chat)?.render(),
        ),
    };
    let disposition = format!(
        "attachment; filename=\"{}.{extension}\"",
        chat.chars()
            .map(
                |c| if c.is_ascii_graphic() && c != '"' && c != '\\' || c == ' ' {
                    c
                } else {
                    '_'
                }
            )
            .collect::<String>()
    );
    Ok((
        [
            (header::CONTENT_TYPE, kind.to_owned()),
            (header::CONTENT_DISPOSITION, disposition),
        ],
        body,
    )
        .into_response())
}

/// The routes over whole chats, branching them included.
pub fn routes(max_upload: Option<usize>) -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .merge(backups::routes())
        .merge(forks::routes(max_upload))
        .routes(routes!(list, create))
        .routes(routes!(recent))
        .routes(routes!(search))
        .routes(routes!(read, delete))
        .routes(routes!(rename))
        .routes(routes!(export))
}
