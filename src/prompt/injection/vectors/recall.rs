//! One turn's retrieval by meaning: the chat, the Data Bank and the lorebooks
//! brought up to date in the store, then queried with the newest messages, as
//! SillyTavern's `rearrangeChat`, `processFiles`, `ingestDataBankAttachments`,
//! `injectDataBankChunks` and `activateWorldInfo` in
//! `public/scripts/extensions/vectors/index.js` do
//! (<https://github.com/SillyTavern/SillyTavern/blob/release/public/scripts/extensions/vectors/index.js>).
//!
//! The store is rebuilt from the files: what a collection lacks is embedded
//! on the turn that finds it missing, and what it holds that the chat or a
//! book no longer does is taken out.

use std::collections::HashSet;
use std::sync::LazyLock;

use regex::{NoExpand, Regex};
use sha2::{Digest, Sha256};

use super::bank::BankFile;
use super::chunks::{self, Cut};
use super::settings::{Files, Settings};
use crate::format::chat::{Chat, Message};
use crate::prompt::injection::prompts::{Place, Prompts};
use crate::prompt::world_info::book::{Book, Entry};
use crate::provider::chat::openrouter::embeddings::Embeddings;
use crate::provider::error::ProviderError;
use crate::store::data_dir::attachments::Attachments;
use crate::store::index::IndexError;
use crate::store::index::vectors::{Found, Item, Vectors};
use crate::store::settings::personas::Role;

/// The key chat memory is raised under, `EXTENSION_PROMPT_TAG`.
pub const CHAT: &str = "3_vectors";

/// The key the Data Bank's chunks are raised under, `EXTENSION_PROMPT_TAG_DB`.
pub const DATA_BANK: &str = "4_vectors_data_bank";

/// The prompt manager's identifier of each prompt retrieval raises, by the
/// key it is raised under, in the order `populateChatCompletion` places them
/// against the main prompt.
pub const PROMPTS: [(&str, &str); 2] = [("vectorsMemory", CHAT), ("vectorsDataBank", DATA_BANK)];

/// `{{text}}` in a template, in any case, as `substituteParamsExtended`
/// matches its names.
static TEXT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\{\{text\}\}").expect("the pattern is valid"));

/// Why retrieval could not run.
#[derive(Debug, thiserror::Error)]
pub enum RecallError {
    #[error("embedding failed: {0}")]
    Provider(#[from] ProviderError),
    #[error("the vector store: {0}")]
    Store(#[from] IndexError),
}

/// What the store's collections of one chat are named after: the card's chat
/// `chat`, or with no `card` the group chat `chat`, which is one collection
/// whoever speaks, as SillyTavern keys it on the chat id. No card's file name
/// is empty, so the two never meet.
pub fn chat_collection(card: Option<&str>, chat: &str) -> String {
    format!("chat:{}/{chat}", card.unwrap_or_default())
}

/// The collection a stored file's chunks are kept in.
pub fn file_collection(url: &str) -> String {
    format!("file:{url}")
}

fn book_collection(name: &str) -> String {
    format!("world:{name}")
}

/// Where retrieval reads and writes, and how it is set up.
pub struct Memory<'a> {
    pub settings: &'a Settings,
    pub embeddings: &'a Embeddings,
    pub store: &'a Vectors,
    /// Where the Data Bank's files are read from.
    pub files: &'a Attachments,
}

/// What one turn recalls for.
pub struct Asked<'a> {
    /// The chat's collection, from [`chat_collection`].
    pub collection: &'a str,
    pub chat: &'a Chat,
    pub bank: &'a [BankFile],
    pub books: &'a [Book],
}

/// An extension prompt retrieval raises.
#[derive(Clone, Debug, PartialEq)]
struct Raised {
    text: String,
    place: Place,
    depth: i64,
    role: Role,
}

/// What retrieval found for a turn.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Recalled {
    /// The indices of the old messages brought back. They go into the prompt
    /// in [`CHAT`]'s text, and so out of the history.
    pub messages: Vec<usize>,
    /// The lorebook entries a query activated, by book name and id, for the
    /// world info scan to take as if their keys had matched.
    pub entries: Vec<(String, i64)>,
    chat: Option<Raised>,
    bank: Option<Raised>,
}

impl Recalled {
    /// Hides the messages brought back, so that the history leaves them out.
    pub fn hide(&self, chat: &mut Chat) {
        for index in &self.messages {
            let _hidden = chat.set_hidden(*index, true);
        }
    }

    /// Raises the chat memory and the Data Bank's chunks.
    pub fn raise(&self, prompts: &mut Prompts) {
        for (key, raised) in [(CHAT, &self.chat), (DATA_BANK, &self.bank)] {
            if let Some(raised) = raised {
                prompts.set(key, &raised.text, raised.place, raised.depth, raised.role);
            }
        }
    }
}

impl Memory<'_> {
    /// Brings the store up to date with the chat, the Data Bank and the books,
    /// and asks it what the newest messages call back.
    ///
    /// The chat's own query ignores the score threshold, because
    /// `queryCollection` in SillyTavern's `src/endpoints/vectors.js` applies
    /// it to the found texts but not to the hashes `rearrangeChat` reads.
    pub async fn recall(&self, asked: &Asked<'_>) -> Result<Recalled, RecallError> {
        let mut out = Recalled::default();
        if !self.settings.enabled() {
            return Ok(out);
        }
        let messages: Vec<(usize, Message<'_>)> = asked
            .chat
            .messages()
            .enumerate()
            .filter(|(_, message)| !message.hidden())
            .collect();
        if let Some(chats) = &self.settings.chats {
            let embedded: Vec<(usize, Message<'_>)> = asked
                .chat
                .messages()
                .enumerate()
                .filter(|(_, message)| chats.keep_hidden || !message.hidden())
                .collect();
            let items = chat_items(&embedded, chats.chunk_size, &self.settings.forced_delimiter);
            self.sync(asked.collection, items).await?;
        }
        let banked = match &self.settings.files {
            Some(files) => self.ingest(asked.bank, files).await?,
            None => Vec::new(),
        };
        let books = match &self.settings.lore {
            Some(lore) => self.sync_books(asked.books, lore.every_entry).await?,
            None => Vec::new(),
        };
        let query = query_text(&messages, self.settings.query);
        if query.is_empty() {
            return Ok(out);
        }
        let Some(vector) = self.embeddings.embed(&[query]).await?.pop() else {
            return Ok(out);
        };
        if let Some(files) = &self.settings.files {
            let found = self
                .query(
                    &banked,
                    &vector,
                    files.chunk_count,
                    self.settings.score_threshold,
                )
                .await?;
            out.bank = bank_text(&found).map(|text| Raised {
                text: filled(&files.template, &text),
                place: files.place,
                depth: files.depth,
                role: files.role,
            });
        }
        if let Some(lore) = &self.settings.lore {
            let found = self
                .query(
                    &books,
                    &vector,
                    lore.max_entries,
                    self.settings.score_threshold,
                )
                .await?;
            out.entries = activated(asked.books, lore.every_entry, &found);
        }
        if let Some(chats) = self
            .settings
            .chats
            .as_ref()
            .filter(|chats| messages.len() >= chats.protect)
        {
            let collections = [asked.collection.to_owned()];
            let found = self
                .query(&collections, &vector, chats.insert, f32::NEG_INFINITY)
                .await?;
            let hashes = unique(&found);
            out.messages = brought_back(&messages, chats.protect, &hashes);
            out.chat = (!out.messages.is_empty()).then(|| Raised {
                text: filled(&chats.template, &chat_text(asked.chat, &out.messages)),
                place: chats.place,
                depth: chats.depth,
                role: Role::System,
            });
        }
        Ok(out)
    }

    /// The chunks of `collections` that come closest to `query`, best first,
    /// each with the collection it lies in, which is what
    /// `queryMultipleCollections` answers `/db-search`.
    pub async fn search(
        &self,
        collections: &[String],
        query: &str,
        top: usize,
        threshold: f32,
    ) -> Result<Vec<Found>, RecallError> {
        let Some(vector) = self.embeddings.embed(&[query.to_owned()]).await?.pop() else {
            return Ok(Vec::new());
        };
        self.query(collections, &vector, top, threshold).await
    }

    async fn query(
        &self,
        collections: &[String],
        vector: &[f32],
        top: usize,
        threshold: f32,
    ) -> Result<Vec<Found>, RecallError> {
        let model = self.space();
        let collections = collections.to_vec();
        let vector = vector.to_vec();
        Ok(self
            .store
            .run(move |store| store.query(&model, &collections, &vector, top, threshold))
            .await?)
    }

    fn space(&self) -> String {
        self.settings.source.space()
    }

    /// Makes `collection` hold `items` and nothing else: embeds the ones it
    /// lacks and takes out the ones whose hash is gone.
    async fn sync(&self, collection: &str, items: Vec<Item>) -> Result<(), RecallError> {
        let model = self.space();
        let target = collection.to_owned();
        let saved = self
            .store
            .run(move |store| store.hashes(&model, &target))
            .await?;
        let current: HashSet<i64> = items.iter().map(|item| item.hash).collect();
        let gone: Vec<i64> = saved.difference(&current).copied().collect();
        let new: Vec<Item> = items
            .into_iter()
            .filter(|item| !saved.contains(&item.hash))
            .collect();
        self.insert(collection, new).await?;
        if !gone.is_empty() {
            let model = self.space();
            let target = collection.to_owned();
            self.store
                .run(move |store| store.remove(&model, &target, &gone))
                .await?;
        }
        Ok(())
    }

    async fn insert(&self, collection: &str, items: Vec<Item>) -> Result<(), RecallError> {
        if items.is_empty() {
            return Ok(());
        }
        let texts: Vec<String> = items.iter().map(|item| item.text.clone()).collect();
        let vectors = self.embeddings.embed(&texts).await?;
        let paired: Vec<(Item, Vec<f32>)> = items.into_iter().zip(vectors).collect();
        let model = self.space();
        let target = collection.to_owned();
        self.store
            .run(move |store| store.insert(&model, &target, &paired))
            .await?;
        Ok(())
    }

    /// `ingestDataBankAttachments`: embeds the chunks of each file the store
    /// holds nothing of yet, and answers the collection each file's chunks
    /// lie in. A file that cannot be read is left out.
    ///
    /// SillyTavern embeds whether or not file retrieval is switched on for a
    /// prompt, which is why this takes the chunking settings rather than
    /// reading them off [`Settings::files`].
    pub async fn ingest(
        &self,
        bank: &[BankFile],
        files: &Files,
    ) -> Result<Vec<String>, RecallError> {
        let mut collections = Vec::new();
        for file in bank {
            let collection = file_collection(&file.url);
            let model = self.space();
            let target = collection.clone();
            let empty = self
                .store
                .run(move |store| store.hashes(&model, &target))
                .await?
                .is_empty();
            if empty {
                let text = match self.files.text(&file.url) {
                    Ok(text) => text,
                    Err(error) => {
                        tracing::warn!(url = %file.url, %error, "a Data Bank file is left out");
                        continue;
                    }
                };
                let whole = file.size <= files.size_threshold * 1024;
                let cut = Cut {
                    size: if whole { 0 } else { files.chunk_size },
                    overlap_percent: files.overlap_percent,
                    forced: &self.settings.forced_delimiter,
                    only_forced: files.only_forced,
                };
                let items = chunks::file(&text, cut)
                    .into_iter()
                    .enumerate()
                    .filter(|(_, chunk)| !chunk.is_empty())
                    .map(|(index, chunk)| Item {
                        hash: hash(&chunk),
                        index: i64::try_from(index).unwrap_or(i64::MAX),
                        text: chunk,
                    })
                    .collect();
                self.insert(&collection, items).await?;
            }
            collections.push(collection);
        }
        Ok(collections)
    }

    /// The first half of `activateWorldInfo`: makes each book's collection
    /// hold the content of its entries that may be activated by meaning, and
    /// answers the collections of the books that have any.
    async fn sync_books(&self, books: &[Book], every: bool) -> Result<Vec<String>, RecallError> {
        let mut collections = Vec::new();
        for book in books {
            let mut seen = HashSet::new();
            let items: Vec<Item> = searched(book, every)
                .filter_map(|entry| {
                    let digest = hash(&entry.content);
                    seen.insert(digest).then(|| Item {
                        hash: digest,
                        index: entry.uid,
                        text: entry.content.clone(),
                    })
                })
                .collect();
            let collection = book_collection(&book.name);
            self.sync(&collection, items).await?;
            if !seen.is_empty() {
                collections.push(collection);
            }
        }
        Ok(collections)
    }
}

/// What the store knows a text by.
fn hash(text: &str) -> i64 {
    let digest = Sha256::digest(text.as_bytes());
    let mut eight = [0u8; 8];
    eight.copy_from_slice(&digest[..8]);
    i64::from_le_bytes(eight)
}

/// `synchronizeChat`'s items: each message with text, cut into chunks that
/// all carry the message's hash and index.
fn chat_items(messages: &[(usize, Message<'_>)], size: usize, forced: &str) -> Vec<Item> {
    messages
        .iter()
        .filter(|(_, message)| !message.text().is_empty())
        .flat_map(|(index, message)| {
            let text = message.text();
            let hash = hash(text);
            let index = i64::try_from(*index).unwrap_or(i64::MAX);
            chunks::message(text, size, forced)
                .into_iter()
                .map(move |chunk| Item {
                    hash,
                    index,
                    text: chunk,
                })
        })
        .collect()
}

/// `getQueryText`: the `count` newest messages with text, newest first, one
/// to a line.
fn query_text(messages: &[(usize, Message<'_>)], count: usize) -> String {
    let lines: Vec<&str> = messages
        .iter()
        .rev()
        .map(|(_, message)| message.text().trim())
        .filter(|text| !text.is_empty())
        .take(count)
        .collect();
    collapse(&lines.join("\n")).trim().to_owned()
}

/// `collapseNewlines`: each run of line breaks as one.
fn collapse(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        if character == '\n' && out.ends_with('\n') {
            continue;
        }
        out.push(character);
    }
    out
}

/// The hashes of `found`, each once, closest first.
fn unique(found: &[Found]) -> Vec<i64> {
    let mut seen = HashSet::new();
    found
        .iter()
        .map(|found| found.item.hash)
        .filter(|hash| seen.insert(*hash))
        .collect()
}

/// The second half of `rearrangeChat`: the messages a query found, leaving
/// out the `protect` newest, each text once, ordered so that the closest
/// comes last, nearest the end of the prompt. With `protect` at zero nothing
/// comes back, because SillyTavern's `chat.slice(-0)` keeps every message.
fn brought_back(messages: &[(usize, Message<'_>)], protect: usize, hashes: &[i64]) -> Vec<usize> {
    if protect == 0 {
        return Vec::new();
    }
    let older = messages.len().saturating_sub(protect);
    let mut seen = HashSet::new();
    let mut found: Vec<(usize, usize)> = messages[..older]
        .iter()
        .filter(|(_, message)| !message.text().is_empty())
        .filter_map(|(index, message)| {
            let hash = hash(message.text());
            let rank = hashes.iter().position(|found| *found == hash)?;
            seen.insert(hash).then_some((*index, rank))
        })
        .collect();
    found.sort_by_key(|(_, rank)| std::cmp::Reverse(*rank));
    found.into_iter().map(|(index, _)| index).collect()
}

/// `getPromptText`: each message brought back as its sender's name and its
/// text, its line breaks collapsed, a blank line between each.
fn chat_text(chat: &Chat, indices: &[usize]) -> String {
    indices
        .iter()
        .filter_map(|index| chat.message(*index))
        .map(|message| {
            let line = format!("{}: {}", message.speaker().name(), message.text());
            collapse(&line).trim().to_owned()
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// `injectDataBankChunks`' text: the chunks found, grouped by file, the file
/// with the closest chunk first and each file's chunks in their order in it,
/// one to a line and each text once.
fn bank_text(found: &[Found]) -> Option<String> {
    if found.is_empty() {
        return None;
    }
    let mut files: Vec<(&str, Vec<&Item>)> = Vec::new();
    for hit in found {
        match files.iter_mut().find(|(name, _)| *name == hit.collection) {
            Some((_, items)) => items.push(&hit.item),
            None => files.push((&hit.collection, vec![&hit.item])),
        }
    }
    let mut text = String::new();
    for (_, mut items) in files {
        items.sort_by_key(|item| item.index);
        let mut texts: Vec<&str> = Vec::new();
        for item in items {
            if !item.text.is_empty() && !texts.contains(&item.text.as_str()) {
                texts.push(&item.text);
            }
        }
        text.push_str(&texts.join("\n"));
        text.push_str("\n\n");
    }
    Some(text)
}

/// The entries of `book` a vector search weighs: switched on, non-constant,
/// with content, and marked `vectorized` unless `every` entry is.
fn searched(book: &Book, every: bool) -> impl Iterator<Item = &Entry> {
    book.entries
        .iter()
        .filter(|entry| !entry.disabled && !entry.constant && !entry.content.is_empty())
        .filter(move |entry| entry.vectorized || every)
}

/// The searched entries whose content a query found, each looked up in the
/// book its collection was made of.
fn activated(books: &[Book], every: bool, found: &[Found]) -> Vec<(String, i64)> {
    let mut out: Vec<(String, i64)> = Vec::new();
    for hit in found {
        let Some(book) = books
            .iter()
            .find(|book| book_collection(&book.name) == hit.collection)
        else {
            continue;
        };
        for entry in searched(book, every).filter(|entry| hash(&entry.content) == hit.item.hash) {
            let named = (book.name.clone(), entry.uid);
            if !out.contains(&named) {
                out.push(named);
            }
        }
    }
    out
}

/// `template` with the found text at each `{{text}}`.
fn filled(template: &str, text: &str) -> String {
    TEXT.replace_all(template, NoExpand(text)).into_owned()
}
