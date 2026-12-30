/// Durable Discover recommender store, local TF-IDF, and hybrid ranking.
pub mod discover;
mod refresh;
/// The embeddings of the vector storage, in a file of their own beside the
/// index.
pub mod vectors;

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use jiff::Timestamp;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;

use super::chats::{ChatInfo, Group, Groups};
use super::data_dir::{DataDir, DataDirError, Kind};

/// Bumped whenever [`SCHEMA`] changes; an index of another version is thrown
/// away and built again from the files.
const VERSION: i64 = 6;

const SCHEMA: &str = "
    CREATE TABLE card (
        file TEXT PRIMARY KEY,
        modified INTEGER NOT NULL,
        size INTEGER NOT NULL,
        name TEXT,
        chat_name TEXT,
        tags TEXT,
        fav INTEGER NOT NULL DEFAULT 0,
        create_date TEXT,
        creator TEXT NOT NULL DEFAULT '',
        profile TEXT NOT NULL DEFAULT '',
        profile_hash INTEGER NOT NULL DEFAULT 0,
        has_lorebook INTEGER NOT NULL DEFAULT 0,
        alt_greetings INTEGER NOT NULL DEFAULT 0
    );
    CREATE TABLE chat (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        in_group INTEGER NOT NULL,
        card TEXT NOT NULL,
        file TEXT NOT NULL,
        modified INTEGER NOT NULL,
        size INTEGER NOT NULL,
        file_size TEXT NOT NULL,
        items INTEGER NOT NULL,
        mes TEXT NOT NULL,
        last_mes TEXT NOT NULL,
        UNIQUE (in_group, card, file)
    );
    CREATE VIRTUAL TABLE message USING fts5(
        text,
        tokenize = 'unicode61 remove_diacritics 2'
    );
";

/// Why the index could not answer.
#[derive(Debug, thiserror::Error)]
pub enum IndexError {
    #[error(transparent)]
    Data(#[from] DataDirError),
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("the index: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error(transparent)]
    Groups(#[from] super::chats::GroupError),
    #[error("vector store limit of {limit} items exceeded")]
    VectorLimitExceeded { limit: usize },
}

/// A card as the index knows it: what the character list shows, without
/// opening the PNG.
#[derive(Clone, Debug, PartialEq)]
pub struct CardEntry {
    /// The file name without `.png`, which names the character everywhere
    /// else in [`super`].
    pub stem: String,
    pub name: String,
    /// The name the character goes by in a chat,
    /// [`Card::chat_name`](crate::format::card::Card::chat_name).
    pub chat_name: String,
    pub tags: Vec<String>,
    /// Whether the card is a favourite.
    pub fav: bool,
    /// The card's `create_date`, in whichever form the card holds it.
    pub create_date: Option<Value>,
    /// The PNG's last change.
    pub modified: Timestamp,
    /// The PNG's length in bytes.
    pub size: u64,
}

/// Extended indexed metadata and bounded prose profile used by the Discover
/// recommender, embeddings, and AI retagging without re-reading every PNG.
#[derive(Clone, Debug, PartialEq)]
pub struct CardProfile {
    pub stem: String,
    pub name: String,
    pub tags: Vec<String>,
    pub fav: bool,
    pub creator: String,
    pub profile: String,
    pub profile_hash: i64,
    pub has_lorebook: bool,
    pub alt_greetings: usize,
    pub modified: Timestamp,
}

/// Aggregated per-character chat depth and recency read from the index.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChatEngagement {
    pub chat_count: usize,
    pub total_messages: usize,
    pub last_modified_ms: i64,
}

/// A chat of any card, as [`Index::recent`] lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recent {
    /// The stem of the card the chat belongs to.
    pub card: String,
    pub chat: ChatInfo,
}

/// Whom a chat belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Owner {
    /// The character whose card has this stem.
    Card(String),
    /// The group with this id.
    Group(String),
}

/// A message whose text matched a search.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub owner: Owner,
    /// The chat's file name without `.jsonl`.
    pub chat: String,
    /// The message's place among the chat's messages, counted from 0 after
    /// the header, as [`crate::format::chat::Chat::message`] counts it.
    pub message: usize,
    pub text: String,
}

#[derive(Debug)]
struct State {
    db: Connection,
    known: refresh::Known,
}

/// A SQLite index over the cards and chats of a data folder, kept at
/// [`DataDir::index`].
///
/// The files stay the truth. Every query first compares each file's last
/// change and length with what the index saw and reads again only the files
/// that differ, so a change made behind taverne's back, by SillyTavern or by
/// hand, shows in the next answer. The index file can be deleted at any time:
/// the next [`Index::open`] builds it again from the files.
#[derive(Debug)]
pub struct Index {
    data: DataDir,
    state: Mutex<State>,
}

impl Index {
    /// Opens the index of `data`, building it when it is missing, unreadable
    /// or of an older layout, and brings it up to date with the files.
    pub fn open(data: DataDir) -> Result<Self, IndexError> {
        let path = data.index();
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(|source| IndexError::Io {
                path: folder.to_path_buf(),
                source,
            })?;
        }
        let db = match connect(&path) {
            Err(error) if not_a_database(&error) => None,
            opened => opened?,
        };
        let db = match db {
            Some(db) => db,
            None => {
                remove(&path)?;
                connect(&path)?.ok_or(rusqlite::Error::InvalidQuery)?
            }
        };
        let known = refresh::Known::load(&db)?;
        let index = Self {
            data,
            state: Mutex::new(State { db, known }),
        };
        index.with(|state, data| {
            refresh::cards(&mut state.db, data, &mut state.known)?;
            refresh::chats(&mut state.db, data, &mut state.known)
        })?;
        Ok(index)
    }

    /// Every card of the characters folder, sorted by file name. A `.png`
    /// that holds no card is left out, as
    /// [`super::characters::Characters::list`] leaves it out.
    pub fn characters(&self) -> Result<Vec<CardEntry>, IndexError> {
        self.with(|state, data| {
            refresh::cards(&mut state.db, data, &mut state.known)?;
            let mut query = state.db.prepare_cached(
                "SELECT file, name, tags, fav, create_date, modified, size, chat_name FROM card
                 WHERE name IS NOT NULL ORDER BY file",
            )?;
            let rows = query.query_map([], |row| {
                Ok(CardEntry {
                    stem: stem(&row.get::<_, String>(0)?, ".png"),
                    name: row.get(1)?,
                    tags: json(row.get::<_, Option<String>>(2)?).unwrap_or_default(),
                    fav: row.get(3)?,
                    create_date: json(row.get::<_, Option<String>>(4)?),
                    modified: Timestamp::from_nanosecond(row.get::<_, i64>(5)?.into())
                        .unwrap_or_default(),
                    size: u64::try_from(row.get::<_, i64>(6)?).unwrap_or_default(),
                    chat_name: row.get(7)?,
                })
            })?;
            Ok(rows.collect::<Result<_, _>>()?)
        })
    }

    /// Every card of the characters folder with its recommender profile fields.
    pub fn card_profiles(&self) -> Result<Vec<CardProfile>, IndexError> {
        self.with(|state, data| {
            refresh::cards(&mut state.db, data, &mut state.known)?;
            let mut query = state.db.prepare_cached(
                "SELECT file, name, tags, fav, creator, profile, profile_hash,
                        has_lorebook, alt_greetings, modified
                 FROM card WHERE name IS NOT NULL ORDER BY file",
            )?;
            let rows = query.query_map([], |row| {
                Ok(CardProfile {
                    stem: stem(&row.get::<_, String>(0)?, ".png"),
                    name: row.get(1)?,
                    tags: json(row.get::<_, Option<String>>(2)?).unwrap_or_default(),
                    fav: row.get(3)?,
                    creator: row.get(4)?,
                    profile: row.get(5)?,
                    profile_hash: row.get(6)?,
                    has_lorebook: row.get(7)?,
                    alt_greetings: usize::try_from(row.get::<_, i64>(8)?).unwrap_or_default(),
                    modified: Timestamp::from_nanosecond(row.get::<_, i64>(9)?.into())
                        .unwrap_or_default(),
                })
            })?;
            Ok(rows.collect::<Result<_, _>>()?)
        })
    }

    /// Aggregated non-group chat counts, message totals, and last activity per card stem.
    pub fn chat_engagement(&self) -> Result<HashMap<String, ChatEngagement>, IndexError> {
        self.with(|state, data| {
            refresh::chats(&mut state.db, data, &mut state.known)?;
            let mut query = state.db.prepare_cached(
                "SELECT card, COUNT(*), SUM(items), MAX(modified)
                 FROM chat WHERE in_group = 0 GROUP BY card",
            )?;
            let rows = query.query_map([], |row| {
                let card: String = row.get(0)?;
                let chat_count = usize::try_from(row.get::<_, i64>(1)?).unwrap_or_default();
                let total_messages = usize::try_from(row.get::<_, i64>(2)?).unwrap_or_default();
                let last_modified_ms = row.get::<_, i64>(3)? / 1_000_000;
                Ok((
                    card,
                    ChatEngagement {
                        chat_count,
                        total_messages,
                        last_modified_ms,
                    },
                ))
            })?;
            Ok(rows.collect::<Result<_, _>>()?)
        })
    }

    /// The chats of the card whose file is `<card>.png`, sorted by file name,
    /// each as [`super::chats::Chats::list`] tells of it.
    pub fn chats(&self, card: &str) -> Result<Vec<ChatInfo>, IndexError> {
        self.with(|state, data| {
            let folder = data.file(Kind::Chats, &[card])?;
            let card = folder.file_name().unwrap_or_default().to_string_lossy();
            refresh::chats(&mut state.db, data, &mut state.known)?;
            let mut query = state.db.prepare_cached(
                "SELECT file, file_size, items, mes, last_mes FROM chat
                 WHERE in_group = 0 AND card = ?1 ORDER BY file",
            )?;
            let rows = query.query_map([&card], chat_info)?;
            Ok(rows.collect::<Result<_, _>>()?)
        })
    }

    /// The chats of every card, the one whose file changed last first, at
    /// most `limit` of them. Group chats are not among them.
    pub fn recent(&self, limit: usize) -> Result<Vec<Recent>, IndexError> {
        self.with(|state, data| {
            refresh::chats(&mut state.db, data, &mut state.known)?;
            let mut query = state.db.prepare_cached(
                "SELECT file, file_size, items, mes, last_mes, card FROM chat
                 WHERE in_group = 0 ORDER BY modified DESC, id DESC LIMIT ?1",
            )?;
            let rows = query.query_map([i64::try_from(limit).unwrap_or(i64::MAX)], |row| {
                Ok(Recent {
                    card: row.get(5)?,
                    chat: chat_info(row)?,
                })
            })?;
            Ok(rows.collect::<Result<_, _>>()?)
        })
    }

    /// The chats of `group`, in the order its `chats` names them, as
    /// SillyTavern's `getGroupPastChats` lists them, each as
    /// [`super::chats::Chats::list`] tells of it. A chat the group names but
    /// whose file is not there is left out.
    pub fn group_chats(&self, group: &Group) -> Result<Vec<ChatInfo>, IndexError> {
        self.with(|state, data| {
            refresh::chats(&mut state.db, data, &mut state.known)?;
            let mut query = state.db.prepare_cached(
                "SELECT file, file_size, items, mes, last_mes FROM chat
                 WHERE in_group = 1 AND card = '' AND file = ?1",
            )?;
            let mut found = Vec::new();
            for chat in group.chats() {
                let Ok(path) = data.file(Kind::GroupChats, &[&format!("{chat}.jsonl")]) else {
                    continue;
                };
                let file = path.file_name().unwrap_or_default().to_string_lossy();
                if let Some(info) = query.query_row([&file], chat_info).optional()? {
                    found.push(info);
                }
            }
            Ok(found)
        })
    }

    /// The messages of every chat that hold each word of `words`, at most
    /// `limit` of them: the chat the index saw change last first, and the last
    /// message of a chat first. The index sees changes in the order of the
    /// files' last change, except that a file put in place with an older time
    /// kept, as a restore from a backup does, counts as changed when it was
    /// seen. A word matches whole words of a
    /// message, without regard to case or accents. A group chat that no group
    /// names is left out, as SillyTavern shows it nowhere. Quotes and operators in
    /// `words` are taken as text, not as SQLite's query syntax.
    pub fn search(&self, words: &str, limit: usize) -> Result<Vec<Hit>, IndexError> {
        self.search_in(words, None, None, limit)
    }

    /// Searches messages matching `words`, optionally restricted to an owner
    /// (card or group) and/or a specific chat stem.
    pub fn search_in(
        &self,
        words: &str,
        wanted_owner: Option<&Owner>,
        wanted_chat: Option<&str>,
        limit: usize,
    ) -> Result<Vec<Hit>, IndexError> {
        let Some(query) = fts_query(words) else {
            return Ok(Vec::new());
        };
        self.with(|state, data| {
            refresh::chats(&mut state.db, data, &mut state.known)?;
            let mut found = state.db.prepare_cached(
                "SELECT chat.in_group, chat.card, chat.file, message.rowid, message.text
                 FROM message JOIN chat ON chat.id = message.rowid >> 32
                 WHERE message MATCH ?1 ORDER BY message.rowid DESC",
            )?;
            let mut rows = found.query(params![query])?;
            let mut owners: Option<HashMap<String, String>> = None;
            let mut hits = Vec::new();
            while hits.len() < limit {
                let Some(row) = rows.next()? else {
                    break;
                };
                let chat = stem(&row.get::<_, String>(2)?, ".jsonl");
                if wanted_chat.is_some_and(|wanted| chat != wanted) {
                    continue;
                }
                let owner = if row.get(0)? {
                    if owners.is_none() {
                        owners = Some(group_of_chat(data)?);
                    }
                    let Some(id) = owners.as_ref().and_then(|map| map.get(&chat)) else {
                        continue;
                    };
                    Owner::Group(id.clone())
                } else {
                    Owner::Card(row.get(1)?)
                };
                if wanted_owner.is_some_and(|wanted| &owner != wanted) {
                    continue;
                }
                hits.push(Hit {
                    owner,
                    chat,
                    message: usize::try_from(row.get::<_, i64>(3)? & 0xffff_ffff)
                        .unwrap_or_default(),
                    text: row.get(4)?,
                });
            }
            Ok(hits)
        })
    }

    fn with<T>(
        &self,
        work: impl FnOnce(&mut State, &DataDir) -> Result<T, IndexError>,
    ) -> Result<T, IndexError> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        work(&mut state, &self.data)
    }
}

/// Which group each group chat belongs to: the first group, by file name,
/// whose `chats` names it.
fn group_of_chat(data: &DataDir) -> Result<HashMap<String, String>, IndexError> {
    let mut owners = HashMap::new();
    for group in Groups::new(data.clone()).list()? {
        for chat in group.chats() {
            owners
                .entry(chat.to_owned())
                .or_insert_with(|| group.id().to_owned());
        }
    }
    Ok(owners)
}

fn chat_info(row: &rusqlite::Row<'_>) -> rusqlite::Result<ChatInfo> {
    let file: String = row.get(0)?;
    Ok(ChatInfo {
        file_id: stem(&file, ".jsonl"),
        file_name: file,
        file_size: row.get(1)?,
        chat_items: usize::try_from(row.get::<_, i64>(2)?).unwrap_or_default(),
        mes: row.get(3)?,
        last_mes: json(Some(row.get(4)?)).unwrap_or_default(),
    })
}

/// The index at `path`, made when the file is new, or `None` when the file
/// holds a database of another layout, which is to be thrown away.
fn connect(path: &std::path::Path) -> rusqlite::Result<Option<Connection>> {
    let db = Connection::open(path)?;
    db.pragma_update(None, "journal_mode", "WAL")?;
    db.pragma_update(None, "synchronous", "NORMAL")?;
    let version: i64 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version == VERSION {
        return Ok(Some(db));
    }
    let tables: Option<String> = db
        .query_row("SELECT name FROM sqlite_schema LIMIT 1", [], |row| {
            row.get(0)
        })
        .optional()?;
    if tables.is_some() {
        return Ok(None);
    }
    db.execute_batch(SCHEMA)?;
    db.pragma_update(None, "user_version", VERSION)?;
    Ok(Some(db))
}

fn not_a_database(error: &rusqlite::Error) -> bool {
    matches!(
        error.sqlite_error_code(),
        Some(rusqlite::ErrorCode::NotADatabase | rusqlite::ErrorCode::DatabaseCorrupt)
    )
}

fn remove(path: &std::path::Path) -> Result<(), IndexError> {
    for suffix in ["", "-wal", "-shm"] {
        let mut named = path.as_os_str().to_owned();
        named.push(suffix);
        let file = PathBuf::from(named);
        match fs::remove_file(&file) {
            Err(source) if source.kind() != io::ErrorKind::NotFound => {
                return Err(IndexError::Io { path: file, source });
            }
            _ => (),
        }
    }
    Ok(())
}

/// `words` as an FTS5 query that wants every word: each one a quoted string,
/// with its own quotes doubled, so that nothing in it reads as syntax
/// (<https://www.sqlite.org/fts5.html#full_text_query_syntax>).
fn fts_query(words: &str) -> Option<String> {
    let quoted: Vec<String> = words
        .split_whitespace()
        .map(|word| format!("\"{}\"", word.replace('"', "\"\"")))
        .collect();
    (!quoted.is_empty()).then(|| quoted.join(" "))
}

fn stem(file: &str, extension: &str) -> String {
    let cut = file.len().saturating_sub(extension.len());
    match file.get(cut..) {
        Some(tail) if tail.eq_ignore_ascii_case(extension) => file[..cut].to_owned(),
        _ => file.to_owned(),
    }
}

fn json<T: serde::de::DeserializeOwned>(text: Option<String>) -> Option<T> {
    serde_json::from_str(&text?).ok()
}
