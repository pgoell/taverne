//! A turn's retrieval from the vector storage, set up from the settings and
//! the keys: who embeds, where the store and the files are, and what the chat
//! draws on.

use crate::api::routes::chats::reply::turn::cast::Home;
use crate::api::state::Shared;
use crate::format::chat::{Chat, Header};
use crate::prompt::injection::vectors::bank;
use crate::prompt::injection::vectors::recall::{Asked, Memory, Recalled, chat_collection};
use crate::prompt::injection::vectors::settings::{self as vectors};
use crate::prompt::world_info::book::Book;
use crate::store::data_dir::attachments::Attachments;
use crate::store::index::vectors::Vectors;
use crate::store::settings::file::Settings;

/// What the turn over `chat`, which lies at `home`, recalls. Retrieval adds to a
/// prompt that is whole without it, so when it fails, for want of a key or
/// because the provider or the store did, the turn goes on without it and the
/// reason is logged, as SillyTavern goes on after its toast.
pub(in crate::api::routes::chats::reply) async fn recall(
    shared: &Shared,
    settings: &Settings,
    home: &Home,
    chat_id: &str,
    chat: &Chat,
    books: &[Book],
) -> Recalled {
    let read = vectors::Settings::read(settings);
    if !read.enabled() {
        return Recalled::default();
    }
    let embeddings = match shared.embeddings(&read.source) {
        Ok(embeddings) => embeddings,
        Err(reason) => {
            tracing::warn!(%reason, "the turn goes without vector storage");
            return Recalled::default();
        }
    };
    let metadata = chat.header().and_then(Header::metadata);
    let card = match home {
        Home::Card(card) => Some(card.as_str()),
        Home::Group => None,
    };
    let avatar = card.map(|card| format!("{card}.png"));
    let bank = bank::data_bank(settings, avatar.as_deref(), metadata);
    let collection = chat_collection(card, chat_id);
    let memory = Memory {
        settings: &read,
        embeddings: &embeddings,
        store: &Vectors::new(shared.data()),
        files: &Attachments::new(shared.data().clone()),
    };
    let asked = Asked {
        collection: &collection,
        chat,
        bank: &bank,
        books,
    };
    memory.recall(&asked).await.unwrap_or_else(|error| {
        tracing::warn!(%error, "the turn goes without vector storage");
        Recalled::default()
    })
}
