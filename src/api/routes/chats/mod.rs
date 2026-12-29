use utoipa_axum::router::OpenApiRouter;

use crate::api::state::Shared;
use crate::format::chat::Timestamp;

pub(crate) mod answer;
pub(crate) mod files;
pub(in crate::api::routes) mod messages;
pub(in crate::api::routes) mod metadata;
pub(crate) mod reply;
mod script;

/// Every route over chats: whole chats, their messages, what one chat alone
/// is set up with, and the scripts that run in it.
pub fn routes(max_upload: Option<usize>) -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .merge(files::routes(max_upload))
        .merge(messages::routes())
        .merge(messages::attachments::routes(max_upload))
        .merge(metadata::routes())
        .merge(reply::routes())
        .merge(script::routes())
}

const CARD: &str = "The card's file name without `.png`.";
const CHAT: &str = "The chat's file name without `.jsonl`.";

/// The moment a change is made, which dates new messages and swipes and
/// throttles backups.
pub(crate) fn now() -> Timestamp {
    Timestamp::from_unix_millis(jiff::Timestamp::now().as_millisecond())
}
