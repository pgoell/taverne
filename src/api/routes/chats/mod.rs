use utoipa_axum::router::OpenApiRouter;

use crate::api::state::Shared;
use crate::format::chat::Timestamp;

pub(crate) mod answer;
pub(crate) mod files;
mod forks;
pub(in crate::api::routes) mod messages;
pub(in crate::api::routes) mod metadata;
mod reply;

/// Every route over chats: whole chats, their messages, and what one chat
/// alone is set up with.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .merge(files::routes())
        .merge(forks::routes())
        .merge(messages::routes())
        .merge(messages::attachments::routes())
        .merge(metadata::routes())
        .merge(reply::routes())
}

const CARD: &str = "The card's file name without `.png`.";
const CHAT: &str = "The chat's file name without `.jsonl`.";

/// The moment a change is made, which dates new messages and swipes and
/// throttles backups.
pub(crate) fn now() -> Timestamp {
    Timestamp::from_unix_millis(jiff::Timestamp::now().as_millisecond())
}
