mod refresh;

use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use jiff::Timestamp;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;

use super::chats::ChatInfo;
use super::data_dir::{DataDir, DataDirError, Kind};

/// Bumped whenever [`SCHEMA`] changes; an index of another version is thrown
/// away and built again from the files.
const VERSION: i64 = 1;

const SCHEMA: &str = "
    CREATE TABLE card (
        file TEXT PRIMARY KEY,
        modified INTEGER NOT NULL,
        size INTEGER NOT NULL,
        name TEXT,
        tags TEXT,
        create_date TEXT
    );
    CREATE TABLE chat (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        card TEXT NOT NULL,
        file TEXT NOT NULL,
        modified INTEGER NOT NULL,
        size INTEGER NOT NULL,
        file_size TEXT NOT NULL,
        items INTEGER NOT NULL,
        mes TEXT NOT NULL,
        last_mes TEXT NOT NULL,
        UNIQUE (card, file)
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
}

/// A card as the index knows it: what the character list shows, without
/// opening the PNG.
#[derive(Clone, Debug, PartialEq)]
pub struct CardEntry {
    /// The file name without `.png`, which names the character everywhere
    /// else in [`super`].
    pub stem: String,
    pub name: String,
    pub tags: Vec<String>,
    /// The card's `create_date`, in whichever form the card holds it.
    pub create_date: Option<Value>,
    /// The PNG's last change.
    pub modified: Timestamp,
    /// The PNG's length in bytes.
    pub size: u64,
}

/// A chat of any card, as [`Index::recent`] lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recent {
    /// The stem of the card the chat belongs to.
    pub card: String,
    pub chat: ChatInfo,
}

/// A message whose text matched a search.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    /// The stem of the card the chat belongs to.
    pub card: String,
    /// The chat's file name without `.jsonl`.
    pub chat: String,
    /// The message's place among the chat's messages, counted from 0 after
    /// the header, as [`crate::format::chat::Chat::message`] counts it.
    pub message: usize,
    pub text: String,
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
    db: Mutex<Connection>,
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
        let index = Self {
            data,
            db: Mutex::new(db),
        };
        index.with(|db, data| {
            refresh::cards(db, data)?;
            refresh::chats(db, data)
        })?;
        Ok(index)
    }

    /// Every card of the characters folder, sorted by file name. A `.png`
    /// that holds no card is left out, as
    /// [`super::characters::Characters::list`] leaves it out.
    pub fn characters(&self) -> Result<Vec<CardEntry>, IndexError> {
        self.with(|db, data| {
            refresh::cards(db, data)?;
            let mut query = db.prepare_cached(
                "SELECT file, name, tags, create_date, modified, size FROM card
                 WHERE name IS NOT NULL ORDER BY file",
            )?;
            let rows = query.query_map([], |row| {
                Ok(CardEntry {
                    stem: stem(&row.get::<_, String>(0)?, ".png"),
                    name: row.get(1)?,
                    tags: json(row.get::<_, Option<String>>(2)?).unwrap_or_default(),
                    create_date: json(row.get::<_, Option<String>>(3)?),
                    modified: Timestamp::from_nanosecond(row.get::<_, i64>(4)?.into())
                        .unwrap_or_default(),
                    size: u64::try_from(row.get::<_, i64>(5)?).unwrap_or_default(),
                })
            })?;
            Ok(rows.collect::<Result<_, _>>()?)
        })
    }

    /// The chats of the card whose file is `<card>.png`, sorted by file name,
    /// each as [`super::chats::Chats::list`] tells of it.
    pub fn chats(&self, card: &str) -> Result<Vec<ChatInfo>, IndexError> {
        self.with(|db, data| {
            let folder = data.file(Kind::Chats, &[card])?;
            let card = folder.file_name().unwrap_or_default().to_string_lossy();
            refresh::chats(db, data)?;
            let mut query = db.prepare_cached(
                "SELECT file, file_size, items, mes, last_mes FROM chat
                 WHERE card = ?1 ORDER BY file",
            )?;
            let rows = query.query_map([&card], |row| chat_info(row, 0))?;
            Ok(rows.collect::<Result<_, _>>()?)
        })
    }

    /// The chats of every card, the one whose file changed last first, at
    /// most `limit` of them.
    pub fn recent(&self, limit: usize) -> Result<Vec<Recent>, IndexError> {
        self.with(|db, data| {
            refresh::chats(db, data)?;
            let mut query = db.prepare_cached(
                "SELECT card, file, file_size, items, mes, last_mes FROM chat
                 ORDER BY modified DESC, id DESC LIMIT ?1",
            )?;
            let rows = query.query_map([i64::try_from(limit).unwrap_or(i64::MAX)], |row| {
                Ok(Recent {
                    card: row.get(0)?,
                    chat: chat_info(row, 1)?,
                })
            })?;
            Ok(rows.collect::<Result<_, _>>()?)
        })
    }

    /// The messages of every chat that hold each word of `words`, at most
    /// `limit` of them: the chat the index saw change last first, and the last
    /// message of a chat first. The index sees changes in the order of the
    /// files' last change, except that a file put in place with an older time
    /// kept, as a restore from a backup does, counts as changed when it was
    /// seen. A word matches whole words of a
    /// message, without regard to case or accents. Quotes and operators in
    /// `words` are taken as text, not as SQLite's query syntax.
    pub fn search(&self, words: &str, limit: usize) -> Result<Vec<Hit>, IndexError> {
        let Some(query) = fts_query(words) else {
            return Ok(Vec::new());
        };
        self.with(|db, data| {
            refresh::chats(db, data)?;
            let mut found = db.prepare_cached(
                "SELECT chat.card, chat.file, message.rowid, message.text
                 FROM message JOIN chat ON chat.id = message.rowid >> 32
                 WHERE message MATCH ?1 ORDER BY message.rowid DESC LIMIT ?2",
            )?;
            let rows = found.query_map(
                params![query, i64::try_from(limit).unwrap_or(i64::MAX)],
                |row| {
                    Ok(Hit {
                        card: row.get(0)?,
                        chat: stem(&row.get::<_, String>(1)?, ".jsonl"),
                        message: usize::try_from(row.get::<_, i64>(2)? & 0xffff_ffff)
                            .unwrap_or_default(),
                        text: row.get(3)?,
                    })
                },
            )?;
            Ok(rows.collect::<Result<_, _>>()?)
        })
    }

    fn with<T>(
        &self,
        work: impl FnOnce(&mut Connection, &DataDir) -> Result<T, IndexError>,
    ) -> Result<T, IndexError> {
        let mut db = self.db.lock().unwrap_or_else(PoisonError::into_inner);
        work(&mut db, &self.data)
    }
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

/// The [`ChatInfo`] of a row whose columns, from `first` on, are `file`,
/// `file_size`, `items`, `mes` and `last_mes`.
fn chat_info(row: &rusqlite::Row<'_>, first: usize) -> rusqlite::Result<ChatInfo> {
    let file: String = row.get(first)?;
    Ok(ChatInfo {
        file_id: stem(&file, ".jsonl"),
        file_name: file,
        file_size: row.get(first + 1)?,
        chat_items: usize::try_from(row.get::<_, i64>(first + 2)?).unwrap_or_default(),
        mes: row.get(first + 3)?,
        last_mes: json(Some(row.get(first + 4)?)).unwrap_or_default(),
    })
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
