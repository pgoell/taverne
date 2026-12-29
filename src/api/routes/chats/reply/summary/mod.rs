//! A chat's running summary: made anew by a quiet prompt after a reply once
//! one is due, made on demand, written by hand and taken back, as the
//! Summarize extension's `onChatEvent`, `forceSummarizeChat`,
//! `onMemoryContentInput` and `onMemoryRestoreClick` in SillyTavern's
//! `public/scripts/extensions/memory/index.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/memory/index.js>).
//!
//! A group's chat summarises the same way, once a round rather than once a
//! reply, and the quiet prompt is built for one member: the one
//! `generateGroupWrapper` hands a `quiet` turn to.

/// The same summary over a group's chat.
mod group;
/// The settings that say when and how a summary is made.
mod settings;

pub(super) use group::after_round;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tokio::sync::mpsc;
use tracing::warn;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use super::group::quiet_speaker;
use super::run::Reply;
use super::turn::cast::{Cast, Ensemble, Home};
use super::turn::{self, Wanted};
use super::{CARD, CHAT, Kind, Shared, key_of, now};
use crate::api::error::{Code, Error, Failure, Json};
use crate::api::routes::chats::answer::{Asked, Rendered};
use crate::api::routes::chats::files::Seen;
use crate::format::chat::Chat;
use crate::prompt::injection::summary::{Settings as Summaries, latest, target};
use crate::store::chats::{ChatError, Folder, Revision};

/// A chat's latest summary.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = summary::Shown)]
pub struct Shown {
    /// The summary, nothing when the chat holds none.
    pub summary: Option<String>,
    /// The index of the message it is on.
    pub index: Option<usize>,
    /// The chat's revision, which the next change sends.
    pub revision: String,
}

impl Shown {
    fn of(chat: &Chat, revision: &Revision) -> Self {
        let found = latest(chat);
        Self {
            summary: found.map(|(_, text)| text.to_owned()),
            index: found.map(|(index, _)| index),
            revision: revision.to_string(),
        }
    }
}

/// The model a summary asked for on demand is made with.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct Picked {
    /// The model to ask, over the one the selected preset names.
    #[serde(default)]
    pub model: Option<String>,
}

/// A summary written by hand.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = summary::Written)]
pub struct Written {
    /// The revision the chat was last read at.
    pub revision: String,
    pub text: String,
}

/// Whose chat is summarised, and whose card the quiet prompt is built for.
enum Who {
    Card(String),
    Group(Ensemble),
}

impl Who {
    fn home(&self) -> Home {
        match self {
            Self::Card(card) => Home::Card(card.clone()),
            Self::Group(_) => Home::Group,
        }
    }

    /// Where the summary is held among the replies under way, beside the
    /// chat's own reply slot: a summary and a reply to the same chat run at
    /// the same time, and two summaries of it do not.
    fn slot(&self, chat: &str) -> String {
        let key = match self {
            Self::Card(card) => key_of(card, chat),
            Self::Group(_) => super::group::key_of(chat),
        };
        format!("{key}#summary")
    }

    /// Who the quiet prompt is built for: the character, or, in a group, the
    /// member `generateGroupWrapper` hands a `quiet` turn to, so the group's
    /// prompt carries that member's card and the nudge in their name.
    fn cast(&self, chat: &Chat) -> Result<Cast, Error> {
        match self {
            Self::Card(card) => Ok(Cast {
                speaker: card.clone(),
                ensemble: None,
                home: None,
            }),
            Self::Group(ensemble) => {
                let member = quiet_speaker(ensemble, chat).ok_or_else(|| {
                    Error::new(Code::NotFound, "no member of the group has a card")
                })?;
                Ok(Cast {
                    speaker: member.strip_suffix(".png").unwrap_or(&member).to_owned(),
                    ensemble: Some(ensemble.clone()),
                    home: None,
                })
            }
        }
    }
}

/// What follows a reply: the summary, when one is due.
pub(super) struct After {
    shared: Shared,
    who: Who,
    chat: String,
    /// The model the reply was asked with, which the summary is asked with
    /// too, or nothing for the one the settings name.
    model: Option<String>,
}

impl After {
    /// What follows a character's reply, and nothing after a reply of a group
    /// chat, which summarises once a round through [`group::after_round`]
    /// instead.
    pub fn of(reply: &Reply) -> Option<Self> {
        Some(Self {
            shared: reply.shared.clone(),
            who: Who::Card(reply.home.card()?.to_owned()),
            chat: reply.chat.clone(),
            model: Some(reply.turn.request.model.clone()),
        })
    }

    /// Summarises the chat when a summary is due and the settings let one be
    /// made.
    pub async fn run(self) {
        let Ok(file) = self.shared.settings() else {
            return;
        };
        let settings = Summaries::read(&file);
        if !settings.summarises || settings.frozen {
            return;
        }
        if let Err(failed) = summarize(&self.shared, &self.who, &self.chat, false, self.model).await
        {
            warn!(chat = %self.chat, error = ?failed, "the summary failed");
        }
    }
}

/// Asks the model for a new summary of the chat when one is due, or whatever
/// came when `force` asks, and puts it where `setMemoryContext` puts it.
/// A summary the chat moved on from while it was made is dropped, as
/// `isContextChanged` drops it.
async fn summarize(
    shared: &Shared,
    who: &Who,
    chat: &str,
    force: bool,
    model: Option<String>,
) -> Result<Option<Shown>, Error> {
    let settings = Summaries::read(&shared.settings()?);
    let slot = who.slot(chat);
    let stop = match shared.replies().start(&slot) {
        Ok(stop) => stop,
        Err(busy) => {
            return if force {
                Err(busy.into_error("a summary of this chat is under way"))
            } else {
                Ok(None)
            };
        }
    };
    let _guard = super::Slot {
        replies: std::sync::Arc::clone(shared.replies()),
        key: slot.clone(),
    };
    ask(shared, who, chat, (force, model), &settings, &slot, stop).await
}

async fn ask(
    shared: &Shared,
    who: &Who,
    chat: &str,
    (force, model): (bool, Option<String>),
    settings: &Summaries,
    slot: &str,
    stop: std::sync::Arc<tokio::sync::Notify>,
) -> Result<Option<Shown>, Error> {
    let home = who.home();
    let opened = shared.chats().open(home.folder(), chat)?;
    let Some(instruction) = settings.due(&opened.chat, force) else {
        return Ok(None);
    };
    let cast = who.cast(&opened.chat)?;
    let length = opened.chat.len();
    let wanted = Wanted {
        kind: Kind::Quiet,
        instruction: &instruction,
        model,
        skip_wian: settings.skip_wian,
        variables: None,
    };
    let mut turn = turn::prepare(shared, &cast, chat, opened.chat, None, wanted).await?;
    turn.ready(shared).await;
    if settings.response_length > 0 {
        turn.request.sampling.max_tokens = Some(settings.response_length);
    }
    let (out, mut events) = mpsc::unbounded_channel();
    let drained = tokio::spawn(async move { while events.recv().await.is_some() {} });
    let done = Reply {
        shared: shared.clone(),
        home: home.clone(),
        chat: chat.to_owned(),
        revision: opened.revision,
        turn,
        stop,
        slot: slot.to_owned(),
        aside: true,
        out,
    }
    .run()
    .await;
    let _drained = drained.await;
    if let Some(failed) = done.error {
        return Err(failed);
    }
    let Some(text) = done.text.filter(|text| !text.is_empty()) else {
        warn!(
            chat = %chat,
            limit = settings.response_length,
            "the summary came back empty, so the chat keeps the one it had; a model that \
             reasons may have spent the whole reply length on thinking",
        );
        return Ok(None);
    };
    keep(shared, &home, chat, length, &text)
}

/// Puts `text` on the message before the last of a chat that is still
/// `length` messages long.
fn keep(
    shared: &Shared,
    home: &Home,
    chat: &str,
    length: usize,
    text: &str,
) -> Result<Option<Shown>, Error> {
    let now_held = shared.chats().open(home.folder(), chat)?;
    if now_held.chat.len() != length {
        return Ok(None);
    }
    shared
        .chats()
        .change(home.folder(), chat, &now_held.revision, now(), |held| {
            write(held, text)
        })?;
    Ok(Some(shown_after(shared, home, chat)?))
}

fn write(held: &mut Chat, text: &str) -> Result<usize, ChatError> {
    let index = target(held.len());
    let mut memory = Map::new();
    memory.insert("memory".to_owned(), Value::from(text));
    if held.set_extra(index, memory) {
        Ok(index)
    } else {
        Err(ChatError::NoMessage(index))
    }
}

fn shown_after(shared: &Shared, home: &Home, chat: &str) -> Result<Shown, Error> {
    let opened = shared.chats().open(home.folder(), chat)?;
    Ok(Shown::of(&opened.chat, &opened.revision))
}

/// Summarises `chat` of `card` on demand and returns the resulting summary text.
pub(crate) async fn summarize_card(
    shared: &Shared,
    card: &str,
    chat: &str,
) -> Result<String, Error> {
    let who = Who::Card(card.to_owned());
    match summarize(shared, &who, chat, true, None).await? {
        Some(shown) => Ok(shown.summary.unwrap_or_default()),
        None => Err(Error::new(
            Code::Conflict,
            "the chat changed while the summary was made, or the model answered nothing",
        )),
    }
}

/// The chat's latest summary, the one its next reply is asked with.
#[utoipa::path(
    get,
    path = "/characters/{card}/chats/{chat}/summary",
    operation_id = "showSummary",
    tag = "summary",
    params(("card" = String, Path, description = CARD), ("chat" = String, Path, description = CHAT)),
    responses(
        (status = OK, description = "The summary.", body = Shown),
        (status = NOT_FOUND, description = "No such chat.", body = Failure),
    ),
)]
async fn show(
    State(shared): State<Shared>,
    Path((card, chat)): Path<(String, String)>,
) -> Result<Rendered<Shown>, Error> {
    let opened = shared.chats().open(Folder::Card(&card), &chat)?;
    Ok(Rendered(
        StatusCode::OK,
        Shown::of(&opened.chat, &opened.revision),
    ))
}

/// Summarises the chat now, whatever came since the last summary and
/// whatever the settings' source, and answers once the summary is kept.
#[utoipa::path(
    post,
    path = "/characters/{card}/chats/{chat}/summary",
    operation_id = "summarize",
    tag = "summary",
    params(("card" = String, Path, description = CARD), ("chat" = String, Path, description = CHAT), Picked),
    responses(
        (status = OK, description = "The new summary.", body = Shown),
        (status = BAD_REQUEST, description = "No model or preset is chosen, or the summary prompt is empty.", body = Failure),
        (status = NOT_FOUND, description = "No such chat.", body = Failure),
        (status = CONFLICT, description = "A summary of this chat is under way, or the chat changed while it was made.", body = Failure),
    ),
)]
async fn force(
    State(shared): State<Shared>,
    Path((card, chat)): Path<(String, String)>,
    Asked(picked): Asked<Picked>,
) -> Result<Rendered<Shown>, Error> {
    forced(&shared, Who::Card(card), &chat, picked.model).await
}

/// Answers the new summary, or says why the chat kept the one it had.
async fn forced(
    shared: &Shared,
    who: Who,
    chat: &str,
    model: Option<String>,
) -> Result<Rendered<Shown>, Error> {
    match summarize(shared, &who, chat, true, model).await? {
        Some(shown) => Ok(Rendered(StatusCode::OK, shown)),
        None => Err(Error::new(
            Code::Conflict,
            "the chat changed while the summary was made, or the model answered nothing",
        )),
    }
}

/// Writes the summary by hand. It goes on the message before the last, as
/// typing into SillyTavern's summary box puts it there.
#[utoipa::path(
    put,
    path = "/characters/{card}/chats/{chat}/summary",
    operation_id = "writeSummary",
    tag = "summary",
    params(("card" = String, Path, description = CARD), ("chat" = String, Path, description = CHAT)),
    request_body = Written,
    responses(
        (status = OK, description = "The summary as the chat now holds it.", body = Shown),
        (status = NOT_FOUND, description = "No such chat, or it has no message.", body = Failure),
        (status = CONFLICT, description = "The chat changed since that revision.", body = Failure),
    ),
)]
async fn write_by_hand(
    State(shared): State<Shared>,
    Path((card, chat)): Path<(String, String)>,
    Json(written): Json<Written>,
) -> Result<Rendered<Shown>, Error> {
    by_hand(&shared, &Home::Card(card), &chat, written)
}

/// Writes `written` where a summary goes, against the revision it names.
fn by_hand(
    shared: &Shared,
    home: &Home,
    chat: &str,
    written: Written,
) -> Result<Rendered<Shown>, Error> {
    shared.chats().change(
        home.folder(),
        chat,
        &Revision::new(written.revision),
        now(),
        |held| write(held, &written.text),
    )?;
    Ok(Rendered(StatusCode::OK, shown_after(shared, home, chat)?))
}

/// Takes the latest summary back, so the one before it goes in again.
#[utoipa::path(
    delete,
    path = "/characters/{card}/chats/{chat}/summary",
    operation_id = "restoreSummary",
    tag = "summary",
    params(("card" = String, Path, description = CARD), ("chat" = String, Path, description = CHAT), Seen),
    responses(
        (status = OK, description = "The summary that goes in now.", body = Shown),
        (status = NOT_FOUND, description = "No such chat, or it holds no summary.", body = Failure),
        (status = CONFLICT, description = "The chat changed since that revision.", body = Failure),
    ),
)]
async fn restore(
    State(shared): State<Shared>,
    Path((card, chat)): Path<(String, String)>,
    Asked(seen): Asked<Seen>,
) -> Result<Rendered<Shown>, Error> {
    restored(&shared, &Home::Card(card), &chat, seen)
}

/// Takes the latest summary of the chat off the message it is on.
fn restored(
    shared: &Shared,
    home: &Home,
    chat: &str,
    seen: Seen,
) -> Result<Rendered<Shown>, Error> {
    shared.chats().change(
        home.folder(),
        chat,
        &Revision::new(seen.revision),
        now(),
        |held| {
            let (index, _) = latest(held).ok_or(ChatError::NoMessage(0))?;
            if held.set_extra_key(index, "memory", None) {
                Ok(index)
            } else {
                Err(ChatError::NoMessage(index))
            }
        },
    )?;
    Ok(Rendered(StatusCode::OK, shown_after(shared, home, chat)?))
}

/// The routes over summaries.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(show, force, write_by_hand, restore))
        .merge(settings::routes())
        .merge(group::routes())
}
