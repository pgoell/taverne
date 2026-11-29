//! A turn's retrieval from the vector storage, set up from the settings and
//! the keys: who embeds, where the store and the files are, and what the chat
//! draws on.

use crate::api::state::Shared;
use crate::format::chat::{Chat, Header};
use crate::prompt::injection::vectors::bank;
use crate::prompt::injection::vectors::recall::{Asked, Memory, Recalled, chat_collection};
use crate::prompt::injection::vectors::settings::{self as vectors, Source};
use crate::prompt::world_info::book::Book;
use crate::provider::key::Key;
use crate::provider::openrouter::embeddings::Embeddings;
use crate::store::data_dir::attachments::Attachments;
use crate::store::index::vectors::Vectors;
use crate::store::settings::file::Settings;

/// OpenAI's API root, where the `openai` source embeds unless the settings
/// name another endpoint.
const OPENAI: &str = "https://api.openai.com/v1";

/// The environment variable that holds an OpenAI key, which wins over the
/// one `secrets.json` keeps.
const OPENAI_KEY_VAR: &str = "OPENAI_API_KEY";

/// The `secrets.json` names of the keys each source uses.
const OPENAI_SECRET: &str = "api_key_openai";
const VLLM_SECRET: &str = "api_key_vllm";

/// What the turn over `chat` of the card `card` recalls, or over a group chat
/// when `card` is `None`: a group's chat is one collection whoever speaks,
/// and draws on no character's Data Bank, as SillyTavern keys the collection
/// on the chat id and finds no `this_chid` in a group. Retrieval adds to a
/// prompt that is whole without it, so when it fails, for want of a key or
/// because the provider or the store did, the turn goes on without it and the
/// reason is logged, as SillyTavern goes on after its toast.
pub(in crate::api::routes::chats::reply) async fn recall(
    shared: &Shared,
    settings: &Settings,
    card: Option<&str>,
    chat_id: &str,
    chat: &Chat,
    books: &[Book],
) -> Recalled {
    let read = vectors::Settings::read(settings);
    if !read.enabled() {
        return Recalled::default();
    }
    let embeddings = match embeddings(shared, &read.source) {
        Ok(embeddings) => embeddings,
        Err(reason) => {
            tracing::warn!(%reason, "the turn goes without vector storage");
            return Recalled::default();
        }
    };
    let metadata = chat.header().and_then(Header::metadata);
    let avatar = card.map(|card| format!("{card}.png")).unwrap_or_default();
    let bank = bank::data_bank(settings, &avatar, metadata);
    let collection = chat_collection(card.unwrap_or_default(), chat_id);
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

/// The client of the source the settings name, with its key.
fn embeddings(shared: &Shared, source: &Source) -> Result<Embeddings, String> {
    let secrets = shared.secrets().map_err(|error| error.to_string())?;
    match source {
        Source::OpenRouter { model } => {
            let (key, _) = shared
                .openrouter_key()
                .map_err(|error| error.to_string())?
                .ok_or("no OpenRouter key is set")?;
            Ok(Embeddings::new(shared.models(), Some(key), model).on_openrouter())
        }
        Source::OpenAi { model, url } => {
            let (key, _) = Key::pick(OPENAI_KEY_VAR, secrets.active(OPENAI_SECRET))
                .ok_or("no OpenAI key is set")?;
            let base = url.as_deref().map_or_else(|| OPENAI.to_owned(), versioned);
            Ok(Embeddings::new(base, Some(key), model))
        }
        Source::Vllm { model, url } if !url.is_empty() => {
            let key = secrets.active(VLLM_SECRET).map(Key::new);
            Ok(Embeddings::new(versioned(url), key, model))
        }
        Source::Vllm { .. } => Err("the vLLM source names no endpoint".to_owned()),
        Source::Other(name) => Err(format!("taverne cannot embed with the {name:?} source")),
    }
}

/// An endpoint's root as the settings hold it, `http://host:port`, with the
/// `/v1` OpenAI's API sits under.
fn versioned(url: &str) -> String {
    let trimmed = url.trim_end_matches('/');
    if trimmed.ends_with("/v1") {
        trimmed.to_owned()
    } else {
        format!("{trimmed}/v1")
    }
}
