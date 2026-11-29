use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use rusqlite::{Connection, Transaction, params};

use super::IndexError;
use crate::format::card;
use crate::format::chat::Chat;
use crate::store::chats::ChatInfo;
use crate::store::data_dir::{DataDir, Kind};

/// What tells one version of a file from the next without reading it: its
/// last change in nanoseconds since 1970, and its length.
type Seen = (i64, i64);

/// A file the folder holds now.
struct Found {
    path: PathBuf,
    card: String,
    file: String,
    seen: Seen,
}

/// Brings the `card` table in line with the characters folder.
pub(super) fn cards(db: &mut Connection, data: &DataDir) -> Result<(), IndexError> {
    let found = stat(data.cards()?);
    let tx = db.transaction()?;
    let mut known: HashMap<String, Seen> = HashMap::new();
    {
        let mut rows = tx.prepare_cached("SELECT file, modified, size FROM card")?;
        for row in rows.query_map([], |row| Ok((row.get(0)?, (row.get(1)?, row.get(2)?))))? {
            let (file, seen) = row?;
            known.insert(file, seen);
        }
    }
    for file in found {
        if known.remove(&file.file) == Some(file.seen) {
            continue;
        }
        let Some(raw) = read(&file.path)? else {
            continue;
        };
        let read = card::read(&raw).ok();
        tx.prepare_cached(
            "INSERT OR REPLACE INTO card (file, modified, size, name, tags, create_date)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )?
        .execute(params![
            file.file,
            file.seen.0,
            file.seen.1,
            read.as_ref().map(|card| &card.name),
            read.as_ref().map(|card| json(&card.tags)),
            read.as_ref()
                .and_then(|card| card.unknown.get("create_date"))
                .map(json),
        ])?;
    }
    for file in known.keys() {
        tx.prepare_cached("DELETE FROM card WHERE file = ?1")?
            .execute([file])?;
    }
    Ok(tx.commit()?)
}

/// Brings the `chat` and `message` tables in line with the chats folder: the
/// chats of the one card whose chats folder is named `card`, or of every card.
pub(super) fn chats(
    db: &mut Connection,
    data: &DataDir,
    card: Option<&str>,
) -> Result<(), IndexError> {
    let found = stat(match card {
        Some(card) => data.chats(card)?,
        None => data.files(Kind::Chats, "jsonl")?,
    });
    let tx = db.transaction()?;
    let mut known: HashMap<(String, String), (i64, Seen)> = HashMap::new();
    {
        let mut rows = tx.prepare_cached(
            "SELECT id, card, file, modified, size FROM chat WHERE ?1 IS NULL OR card = ?1",
        )?;
        let read = rows.query_map([card], |row| {
            Ok((
                (row.get(1)?, row.get(2)?),
                (row.get(0)?, (row.get(3)?, row.get(4)?)),
            ))
        })?;
        for row in read {
            let (key, value) = row?;
            known.insert(key, value);
        }
    }
    let mut changed = Vec::new();
    for file in found {
        let before = known.remove(&(file.card.clone(), file.file.clone()));
        match before {
            Some((_, seen)) if seen == file.seen => (),
            Some((id, _)) => {
                forget(&tx, id)?;
                changed.push(file);
            }
            None => changed.push(file),
        }
    }
    for (id, _) in known.values() {
        forget(&tx, *id)?;
    }
    changed.sort_by_key(|file| file.seen);
    for file in &changed {
        store(&tx, file)?;
    }
    Ok(tx.commit()?)
}

/// Writes the chat `file` holds, with each of its messages, under an id above
/// every id before it, so that the chat read last has the highest id. A
/// message's row in `message` is the chat's id in the high 32 bits and the
/// message's place in the low ones, so that a chat's messages are one range of
/// rows and the rows run in the order the chats were read.
fn store(tx: &Transaction<'_>, file: &Found) -> Result<(), IndexError> {
    let info = match ChatInfo::read(&file.path) {
        Ok(info) => info,
        Err(source) if source.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(source) => return Err(io_error(&file.path, source)),
    };
    let Some(raw) = read(&file.path)? else {
        return Ok(());
    };
    tx.prepare_cached(
        "INSERT INTO chat (card, file, modified, size, file_size, items, mes, last_mes)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )?
    .execute(params![
        file.card,
        file.file,
        file.seen.0,
        file.seen.1,
        info.file_size,
        i64::try_from(info.chat_items).unwrap_or(i64::MAX),
        info.mes,
        json(&info.last_mes),
    ])?;
    let id = tx.last_insert_rowid();
    let chat = Chat::parse(&String::from_utf8_lossy(&raw));
    let mut add = tx.prepare_cached("INSERT INTO message (rowid, text) VALUES (?1, ?2)")?;
    for (place, message) in (0..=u32::MAX).zip(chat.messages()) {
        add.execute(params![id << 32 | i64::from(place), message.text()])?;
    }
    Ok(())
}

/// Takes the chat `id` and its messages out of the index.
fn forget(tx: &Transaction<'_>, id: i64) -> Result<(), IndexError> {
    tx.prepare_cached("DELETE FROM message WHERE rowid BETWEEN ?1 AND ?2")?
        .execute([id << 32, id << 32 | 0xffff_ffff])?;
    tx.prepare_cached("DELETE FROM chat WHERE id = ?1")?
        .execute([id])?;
    Ok(())
}

/// The files of `paths` that are still there, each with the folder above it
/// and what it looks like now.
fn stat(paths: Vec<PathBuf>) -> Vec<Found> {
    paths
        .into_iter()
        .filter_map(|path| {
            let found = fs::metadata(&path).ok()?;
            let modified = found
                .modified()
                .ok()
                .and_then(|when| when.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |since| {
                    i64::try_from(since.as_nanos()).unwrap_or(i64::MAX)
                });
            let size = i64::try_from(found.len()).unwrap_or(i64::MAX);
            Some(Found {
                card: name(path.parent()?),
                file: name(&path),
                seen: (modified, size),
                path,
            })
        })
        .collect()
}

fn read(path: &Path) -> Result<Option<Vec<u8>>, IndexError> {
    match fs::read(path) {
        Ok(raw) => Ok(Some(raw)),
        Err(source) if source.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(io_error(path, source)),
    }
}

fn io_error(path: &Path, source: io::Error) -> IndexError {
    IndexError::Io {
        path: path.to_path_buf(),
        source,
    }
}

fn name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn json(value: &impl serde::Serialize) -> String {
    serde_json::to_string(value).unwrap_or_default()
}
