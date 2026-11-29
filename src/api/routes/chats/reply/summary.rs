//! A chat's running summary: made anew by a quiet prompt after a reply once
//! one is due, made on demand, written by hand and taken back, as the
//! Summarize extension's `onChatEvent`, `forceSummarizeChat`,
//! `onMemoryContentInput` and `onMemoryRestoreClick` in SillyTavern's
//! `public/scripts/extensions/memory/index.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/memory/index.js>).

use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tokio::sync::mpsc;
use tracing::warn;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use super::run::Reply;
use super::turn::cast::{Cast, Home};
use super::turn::{self, Wanted};
use super::{CARD, CHAT, Kind, Shared, key_of, now};
use crate::api::error::{Code, Error, Failure, Json};
use crate::api::routes::chats::answer::{Asked, Rendered};
use crate::api::routes::chats::files::Seen;
use crate::format::chat::Chat;
use crate::prompt::injection::summary::{self, AT, Settings as Summaries, latest, target};
use crate::provider::error::ProviderError;
use crate::provider::openrouter::client::KEY_VAR;
use crate::store::chats::{ChatError, Folder, Revision};
use crate::store::settings::file::Settings;
use crate::store::settings::secrets::Service;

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

/// What follows a reply: the summary, when one is due.
pub(super) struct After {
    shared: Shared,
    card: Option<String>,
    chat: String,
    /// The model the reply was asked with, which the summary is asked with
    /// too.
    model: String,
}

impl After {
    pub fn of(reply: &Reply) -> Self {
        Self {
            shared: reply.shared.clone(),
            card: reply.home.card().map(str::to_owned),
            chat: reply.chat.clone(),
            model: reply.turn.request.model.clone(),
        }
    }

    /// Summarises the chat when a summary is due and the settings let one be
    /// made. Only a character's chat summarises after a reply.
    pub async fn run(self) {
        let Some(card) = self.card else {
            return;
        };
        let Ok(file) = self.shared.settings() else {
            return;
        };
        let settings = Summaries::read(&file);
        if !settings.summarises || settings.frozen {
            return;
        }
        if let Err(failed) =
            summarize(&self.shared, card, &self.chat, false, Some(self.model)).await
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
    card: String,
    chat: &str,
    force: bool,
    model: Option<String>,
) -> Result<Option<Shown>, Error> {
    let settings = Summaries::read(&shared.settings()?);
    let slot = format!("{}#summary", key_of(&card, chat));
    let Some(stop) = shared.replies().start(&slot) else {
        return if force {
            Err(Error::new(
                Code::Conflict,
                "a summary of this chat is under way",
            ))
        } else {
            Ok(None)
        };
    };
    let made = ask(shared, card, chat, (force, model), &settings, &slot, stop).await;
    shared.replies().finish(&slot);
    made
}

async fn ask(
    shared: &Shared,
    card: String,
    chat: &str,
    (force, model): (bool, Option<String>),
    settings: &Summaries,
    slot: &str,
    stop: std::sync::Arc<tokio::sync::Notify>,
) -> Result<Option<Shown>, Error> {
    let cast = Cast {
        speaker: card,
        ensemble: None,
        home: None,
    };
    let home = cast.home();
    let opened = shared.chats().open(home.folder(), chat)?;
    let Some(instruction) = settings.due(&opened.chat, force) else {
        return Ok(None);
    };
    let length = opened.chat.len();
    let (key, _) = shared
        .key(Service::OpenRouter)?
        .ok_or_else(|| ProviderError::NoKey {
            var: KEY_VAR.to_owned(),
        })?;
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
    let (out, mut events) = mpsc::channel(64);
    let drained = tokio::spawn(async move { while events.recv().await.is_some() {} });
    let done = Reply {
        shared: shared.clone(),
        home: home.clone(),
        chat: chat.to_owned(),
        revision: opened.revision,
        turn,
        key,
        stop,
        slot: slot.to_owned(),
        out,
    }
    .run()
    .await;
    let _drained = drained.await;
    if let Some(failed) = done.error {
        return Err(failed);
    }
    let Some(text) = done.text.filter(|text| !text.is_empty()) else {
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
    match summarize(&shared, card, &chat, true, picked.model).await? {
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
    let home = Home::Card(card);
    shared.chats().change(
        home.folder(),
        &chat,
        &Revision::new(written.revision),
        now(),
        |held| write(held, &written.text),
    )?;
    Ok(Rendered(
        StatusCode::OK,
        shown_after(&shared, &home, &chat)?,
    ))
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
    let home = Home::Card(card);
    shared.chats().change(
        home.folder(),
        &chat,
        &Revision::new(seen.revision),
        now(),
        |held| {
            let (index, _) = latest(held).ok_or(ChatError::NoMessage(0))?;
            if held.remove_extra(index, "memory") {
                Ok(index)
            } else {
                Err(ChatError::NoMessage(index))
            }
        },
    )?;
    Ok(Rendered(
        StatusCode::OK,
        shown_after(&shared, &home, &chat)?,
    ))
}

/// The summary settings, under the names SillyTavern's
/// `extension_settings.memory` gives them. An answer carries every one; a
/// change carries only the ones it changes.
#[derive(Debug, Default, Deserialize, Serialize, ToSchema)]
#[schema(as = summary::Settings)]
#[serde(deny_unknown_fields)]
pub struct Options {
    /// `main` summarises with the chat's own model after a reply; `extras`,
    /// SillyTavern's default, and `webllm` summarise nothing here.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// No new summaries, though the last one still goes in.
    #[serde(rename = "memoryFrozen", skip_serializing_if = "Option::is_none")]
    pub memory_frozen: Option<bool>,
    /// The summary prompt goes without the world info entries at a depth.
    #[serde(rename = "SkipWIAN", skip_serializing_if = "Option::is_none")]
    pub skip_wian: Option<bool>,
    /// The instruction, `{{words}}` in it standing for `promptWords`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    /// The text the summary goes in at `{{summary}}`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    /// -1 nowhere, 0 below the main prompt, 2 above it, 1 in the chat at
    /// `depth`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<i64>,
    /// 0 system, 1 user, 2 assistant.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub depth: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scan: Option<bool>,
    /// How long the summary should be, in words.
    #[serde(rename = "promptWords", skip_serializing_if = "Option::is_none")]
    pub prompt_words: Option<i64>,
    /// How many messages call for a new summary; 0 makes none unasked.
    #[serde(rename = "promptInterval", skip_serializing_if = "Option::is_none")]
    pub prompt_interval: Option<i64>,
    /// How many words call for a new summary; 0 never does.
    #[serde(rename = "promptForceWords", skip_serializing_if = "Option::is_none")]
    pub prompt_force_words: Option<i64>,
    /// The reply length the summary is asked with; 0 for the preset's.
    #[serde(
        rename = "overrideResponseLength",
        skip_serializing_if = "Option::is_none"
    )]
    pub override_response_length: Option<i64>,
}

/// The summary settings, each at SillyTavern's default where `settings.json`
/// holds none.
#[utoipa::path(
    get,
    path = "/summary/settings",
    operation_id = "showSummarySettings",
    tag = "summary",
    responses((status = OK, description = "Every setting.", body = Options)),
)]
async fn settings(State(shared): State<Shared>) -> Result<axum::Json<Map<String, Value>>, Error> {
    Ok(axum::Json(summary::view(&shared.settings()?)))
}

/// Changes the summary settings named, and leaves the rest. They are kept in
/// `settings.json` where SillyTavern keeps them.
#[utoipa::path(
    put,
    path = "/summary/settings",
    operation_id = "changeSummarySettings",
    tag = "summary",
    request_body = Options,
    responses(
        (status = OK, description = "Every setting, as it now stands.", body = Options),
        (status = BAD_REQUEST, description = "A setting taverne does not know, or of the wrong type.", body = Failure),
    ),
)]
async fn change_settings(
    State(shared): State<Shared>,
    Json(changed): Json<Options>,
) -> Result<axum::Json<Map<String, Value>>, Error> {
    let changed = match serde_json::to_value(changed) {
        Ok(Value::Object(fields)) => fields,
        _ => Map::new(),
    };
    Settings::change::<_, Error>(shared.data(), |file| {
        let mut held = file
            .at(&AT)
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        held.extend(changed);
        file.set(&AT, Value::Object(held));
        Ok(())
    })?;
    Ok(axum::Json(summary::view(&shared.settings()?)))
}

/// The routes over summaries.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(show, force, write_by_hand, restore))
        .routes(routes!(settings, change_settings))
}
