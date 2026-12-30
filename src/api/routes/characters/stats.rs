use std::collections::BTreeMap;

use axum::extract::State;
use jiff::Timestamp;
use serde::Serialize;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::Error;
use crate::api::state::Shared;
use crate::store::characters::stats::{Stats, Usage};

/// How much one character was chatted with. A count is `null` where
/// SillyTavern's own tally of it came to no number.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = stats::Usage)]
pub struct Counted {
    /// Milliseconds spent generating the character's messages and swipes.
    pub total_gen_time: Option<i64>,
    pub user_word_count: Option<i64>,
    pub non_user_word_count: Option<i64>,
    /// The user's messages, each swipe counted as a message.
    pub user_msg_count: Option<i64>,
    /// The other messages, each swipe counted as a message.
    pub non_user_msg_count: Option<i64>,
    pub total_swipe_count: Option<i64>,
    /// The bytes of every chat file together.
    pub chat_size: Option<i64>,
    /// The last change of the newest chat, in milliseconds since the Unix
    /// epoch; `0` without chats.
    pub date_last_chat: Option<i64>,
    /// When the user first wrote, in milliseconds since the Unix epoch;
    /// `253402300799999`, the last moment of the year 9999, before that.
    pub date_first_chat: Option<i64>,
}

/// The usage of every character.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = stats::Shown)]
pub struct Shown {
    /// By the stem of the character's card.
    pub characters: BTreeMap<String, Counted>,
    /// When the stats were last worked out or changed, in milliseconds since
    /// the Unix epoch.
    pub timestamp: Option<i64>,
}

impl Shown {
    fn of(stats: Stats) -> Self {
        let characters = stats
            .characters
            .into_iter()
            .map(|(file, usage)| {
                let stem = file.strip_suffix(".png").unwrap_or(&file).to_owned();
                (stem, Counted::of(usage))
            })
            .collect();
        Self {
            characters,
            timestamp: stats.timestamp,
        }
    }
}

impl Counted {
    fn of(usage: Usage) -> Self {
        Self {
            total_gen_time: usage.total_gen_time,
            user_word_count: usage.user_word_count,
            non_user_word_count: usage.non_user_word_count,
            user_msg_count: usage.user_msg_count,
            non_user_msg_count: usage.non_user_msg_count,
            total_swipe_count: usage.total_swipe_count,
            chat_size: usage.chat_size,
            date_last_chat: usage.date_last_chat,
            date_first_chat: usage.date_first_chat,
        }
    }
}

/// The usage stats of every character, as SillyTavern keeps them in
/// `stats.json`.
///
/// A data folder without that file gets one worked out from its chats first,
/// as SillyTavern does when it starts.
#[utoipa::path(
    get,
    path = "/stats",
    operation_id = "readStats",
    tag = "characters",
    responses((status = OK, description = "The stats.", body = Shown)),
)]
async fn read(State(shared): State<Shared>) -> Result<axum::Json<Shown>, Error> {
    let stats = tokio::task::spawn_blocking(move || Stats::read(shared.data())).await??;
    Ok(axum::Json(Shown::of(stats)))
}

/// Works the usage stats out again from every chat, as SillyTavern's
/// "Recalculate" does, and writes them to `stats.json`.
#[utoipa::path(
    post,
    path = "/stats/recalculate",
    operation_id = "recalculateStats",
    tag = "characters",
    responses((status = OK, description = "The stats as worked out now.", body = Shown)),
)]
async fn recalculate(State(shared): State<Shared>) -> Result<axum::Json<Shown>, Error> {
    let now = Timestamp::now().as_millisecond();
    let stats =
        tokio::task::spawn_blocking(move || Stats::recalculate(shared.data(), now)).await??;
    Ok(axum::Json(Shown::of(stats)))
}

/// The routes over the usage stats.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(read))
        .routes(routes!(recalculate))
}
