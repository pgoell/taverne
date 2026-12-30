use std::collections::HashMap;
use std::fs::{self, Metadata};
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

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
struct ChatKey {
    is_group: bool,
    card: String,
    file: String,
}

/// What the index already holds in SQLite, kept in memory so a refresh with no
/// file changes opens no transaction and reads no rows back from SQLite.
#[derive(Debug, Default)]
pub(super) struct Known {
    cards: HashMap<String, Seen>,
    chats: HashMap<ChatKey, (i64, Seen)>,
    seen_cards: Option<u64>,
    seen_chats: Option<u64>,
}

impl Known {
    pub(super) fn load(db: &Connection) -> Result<Self, IndexError> {
        let mut cards = HashMap::new();
        {
            let mut rows = db.prepare_cached("SELECT file, modified, size FROM card")?;
            for row in rows.query_map([], |row| Ok((row.get(0)?, (row.get(1)?, row.get(2)?))))? {
                let (file, seen) = row?;
                cards.insert(file, seen);
            }
        }
        let mut chats = HashMap::new();
        {
            let mut rows =
                db.prepare_cached("SELECT id, in_group, card, file, modified, size FROM chat")?;
            let read = rows.query_map([], |row| {
                Ok((
                    ChatKey {
                        is_group: row.get(1)?,
                        card: row.get(2)?,
                        file: row.get(3)?,
                    },
                    (row.get(0)?, (row.get(4)?, row.get(5)?)),
                ))
            })?;
            for row in read {
                let (key, value) = row?;
                chats.insert(key, value);
            }
        }
        Ok(Self {
            cards,
            chats,
            seen_cards: None,
            seen_chats: None,
        })
    }

    pub(super) fn chat_ids(&self, wanted: impl Fn(bool, &str, &str) -> bool) -> Vec<i64> {
        let mut ids: Vec<i64> = self
            .chats
            .iter()
            .filter(|(key, _)| wanted(key.is_group, &key.card, &key.file))
            .map(|(_, (id, _))| *id)
            .collect();
        ids.sort_unstable_by(|left, right| right.cmp(left));
        ids
    }
}

/// A file the folder holds now.
struct Found {
    path: PathBuf,
    key: ChatKey,
    seen: Seen,
}

/// Brings the `card` table in line with the characters folder.
pub(super) fn cards(
    db: &mut Connection,
    data: &DataDir,
    known: &mut Known,
) -> Result<(), IndexError> {
    let generation = data.is_sole_writer().then(|| data.cards_generation());
    if generation.is_some() && generation == known.seen_cards {
        return Ok(());
    }
    let found = scan_folder(&data.path(Kind::Characters), "png", false, "")?;
    if cards_match(&found, &known.cards) {
        known.seen_cards = generation;
        return Ok(());
    }
    let tx = db.transaction()?;
    let mut kept = known.cards.clone();
    let mut updated = HashMap::with_capacity(found.len());
    for file in found {
        let name = &file.key.file;
        if kept.remove(name) == Some(file.seen) {
            updated.insert(file.key.file, file.seen);
            continue;
        }
        let Ok(raw) = fs::read(&file.path) else {
            tx.prepare_cached("DELETE FROM card WHERE file = ?1")?
                .execute([name])?;
            continue;
        };
        let read = card::read(&raw).ok();
        let profile = read.as_ref().map(profile_text).unwrap_or_default();
        let profile_hash = read
            .as_ref()
            .map(|card| fnv1a_hash(&profile, card))
            .unwrap_or_default();
        tx.prepare_cached(
            "INSERT OR REPLACE INTO card (
                file, modified, size, name, tags, fav, create_date,
                creator, profile, profile_hash, has_lorebook, alt_greetings, chat_name
             )
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        )?
        .execute(params![
            name,
            file.seen.0,
            file.seen.1,
            read.as_ref().map(|card| &card.name),
            read.as_ref().map(|card| json(&card.tags)),
            read.as_ref().is_some_and(|card| card.extensions.fav),
            read.as_ref()
                .and_then(|card| card.unknown.get("create_date"))
                .map(json),
            read.as_ref()
                .map(|card| card.creator.trim())
                .unwrap_or_default(),
            profile,
            profile_hash,
            read.as_ref().is_some_and(has_embedded_lorebook),
            read.as_ref()
                .map(|card| i64::try_from(card.alternate_greetings.len()).unwrap_or(i64::MAX))
                .unwrap_or_default(),
            read.as_ref().map(card::Card::chat_name),
        ])?;
        updated.insert(file.key.file, file.seen);
    }
    for file in kept.keys() {
        tx.prepare_cached("DELETE FROM card WHERE file = ?1")?
            .execute([file])?;
    }
    tx.commit()?;
    known.cards = updated;
    known.seen_cards = generation;
    Ok(())
}

fn has_embedded_lorebook(card: &crate::format::card::Card) -> bool {
    let Some(entries) = card
        .character_book
        .as_ref()
        .and_then(serde_json::Value::as_object)
        .and_then(|book| book.get("entries"))
    else {
        return false;
    };
    match entries {
        serde_json::Value::Array(items) => !items.is_empty(),
        serde_json::Value::Object(items) => !items.is_empty(),
        _ => false,
    }
}

/// Brings the `chat` and `message` tables in line with the chats folders: the
/// chats of every card and every group chat, so that the chats one refresh stores, in the order of
/// their last change, always come after those of the refreshes before it.
pub(super) fn chats(
    db: &mut Connection,
    data: &DataDir,
    known: &mut Known,
) -> Result<(), IndexError> {
    let generation = data.is_sole_writer().then(|| data.chats_generation());
    if generation.is_some() && generation == known.seen_chats {
        return Ok(());
    }
    let mut found = scan_card_chats(&data.path(Kind::Chats))?;
    found.extend(scan_folder(
        &data.path(Kind::GroupChats),
        "jsonl",
        true,
        "",
    )?);
    if chats_match(&found, &known.chats) {
        known.seen_chats = generation;
        return Ok(());
    }
    let tx = db.transaction()?;
    let mut kept = known.chats.clone();
    let mut updated = HashMap::with_capacity(found.len());
    let mut changed = Vec::new();
    for file in found {
        match kept.remove(&file.key) {
            Some((id, seen)) if seen == file.seen => {
                updated.insert(file.key, (id, seen));
            }
            Some((id, _)) => {
                forget(&tx, id)?;
                changed.push(file);
            }
            None => changed.push(file),
        }
    }
    for (id, _) in kept.values() {
        forget(&tx, *id)?;
    }
    changed.sort_by_key(|file| file.seen);
    for file in &changed {
        if let Some(id) = store(&tx, file)? {
            updated.insert(file.key.clone(), (id, file.seen));
        }
    }
    tx.commit()?;
    known.chats = updated;
    known.seen_chats = generation;
    Ok(())
}

fn cards_match(found: &[Found], known: &HashMap<String, Seen>) -> bool {
    found.len() == known.len()
        && found
            .iter()
            .all(|file| known.get(&file.key.file) == Some(&file.seen))
}

fn chats_match(found: &[Found], known: &HashMap<ChatKey, (i64, Seen)>) -> bool {
    found.len() == known.len()
        && found.iter().all(|file| {
            known
                .get(&file.key)
                .is_some_and(|(_, seen)| *seen == file.seen)
        })
}

/// Writes the chat `file` holds, with each of its messages, or nothing when
/// the file cannot be read, so that the next refresh tries it again and one
/// such file keeps no query from answering. It goes under an id above
/// every id before it, so that the chat read last has the highest id. A
/// message's row in `message` is the chat's id in the high 32 bits and the
/// message's place in the low ones, so that a chat's messages are one range of
/// rows and the rows run in the order the chats were read.
fn store(tx: &Transaction<'_>, file: &Found) -> Result<Option<i64>, IndexError> {
    let Ok((found, raw)) = fs::metadata(&file.path).and_then(|found| {
        let raw = fs::read(&file.path)?;
        Ok((found, raw))
    }) else {
        return Ok(None);
    };
    let text = String::from_utf8_lossy(&raw);
    let info = ChatInfo::of(&file.path, &found, &text);
    tx.prepare_cached(
        "INSERT INTO chat (in_group, card, file, modified, size, file_size, items, mes, last_mes)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
    )?
    .execute(params![
        file.key.is_group,
        file.key.card,
        file.key.file,
        file.seen.0,
        file.seen.1,
        info.file_size,
        i64::try_from(info.chat_items).unwrap_or(i64::MAX),
        info.mes,
        json(&info.last_mes),
    ])?;
    let id = tx.last_insert_rowid();
    let chat = Chat::parse(&text);
    let mut add = tx.prepare_cached("INSERT INTO message (rowid, text) VALUES (?1, ?2)")?;
    for (place, at) in (0..=u32::MAX).zip(0..chat.len()) {
        if let Some(message) = chat.message(at) {
            add.execute(params![id << 32 | i64::from(place), message.text()])?;
        }
    }
    Ok(Some(id))
}

/// Takes the chat `id` and its messages out of the index.
fn forget(tx: &Transaction<'_>, id: i64) -> Result<(), IndexError> {
    tx.prepare_cached("DELETE FROM message WHERE rowid BETWEEN ?1 AND ?2")?
        .execute([id << 32, id << 32 | 0xffff_ffff])?;
    tx.prepare_cached("DELETE FROM chat WHERE id = ?1")?
        .execute([id])?;
    Ok(())
}

fn scan_card_chats(chats_root: &Path) -> Result<Vec<Found>, IndexError> {
    let read = match fs::read_dir(chats_root) {
        Ok(read) => read,
        Err(source) if source.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => {
            return Err(IndexError::Io {
                path: chats_root.to_path_buf(),
                source,
            });
        }
    };
    let mut found = Vec::new();
    for entry in read {
        let entry = entry.map_err(|source| IndexError::Io {
            path: chats_root.to_path_buf(),
            source,
        })?;
        let path = entry.path();
        if !entry.file_type().is_ok_and(|kind| kind.is_dir()) && !path.is_dir() {
            continue;
        }
        let card = entry.file_name().to_string_lossy().into_owned();
        found.extend(scan_folder(&path, "jsonl", false, &card)?);
    }
    Ok(found)
}

fn scan_folder(
    folder: &Path,
    extension: &str,
    group: bool,
    card: &str,
) -> Result<Vec<Found>, IndexError> {
    let read = match fs::read_dir(folder) {
        Ok(read) => read,
        Err(source) if source.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => {
            return Err(IndexError::Io {
                path: folder.to_path_buf(),
                source,
            });
        }
    };
    let mut found = Vec::new();
    for entry in read {
        let entry = entry.map_err(|source| IndexError::Io {
            path: folder.to_path_buf(),
            source,
        })?;
        let path = entry.path();
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
        {
            continue;
        }
        let meta = match entry.metadata() {
            Ok(meta) if meta.file_type().is_symlink() => fs::metadata(&path),
            read => read,
        };
        let Ok(meta) = meta else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        found.push(Found {
            key: ChatKey {
                is_group: group,
                card: card.to_owned(),
                file: entry.file_name().to_string_lossy().into_owned(),
            },
            seen: seen_of(&meta),
            path,
        });
    }
    Ok(found)
}

fn seen_of(found: &Metadata) -> Seen {
    let modified = found
        .modified()
        .ok()
        .and_then(|when| when.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| {
            i64::try_from(since.as_nanos()).unwrap_or(i64::MAX)
        });
    let size = i64::try_from(found.len()).unwrap_or(i64::MAX);
    (modified, size)
}

fn json(value: &impl serde::Serialize) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

const MAX_PROFILE_BYTES: usize = 6_000;
const MAX_FIRST_MES_BYTES: usize = 1_200;

fn push_section(out: &mut String, label: &str, text: &str, max_bytes: usize) {
    let trimmed = text.trim();
    if trimmed.is_empty() || out.len() >= MAX_PROFILE_BYTES {
        return;
    }
    if !out.is_empty() {
        out.push('\n');
    }
    out.push_str(label);
    out.push_str(": ");
    let budget = (MAX_PROFILE_BYTES.saturating_sub(out.len())).min(max_bytes);
    out.push_str(truncate_utf8(trimmed, budget));
}

fn truncate_utf8(text: &str, max_bytes: usize) -> &str {
    if text.len() <= max_bytes {
        return text;
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

fn profile_text(card: &card::Card) -> String {
    let mut out = String::new();
    push_section(&mut out, "Name", &card.name, 200);
    if !card.creator.trim().is_empty() {
        push_section(&mut out, "Creator", &card.creator, 120);
    }
    if !card.tags.is_empty() {
        let joined = card.tags.join(", ");
        push_section(&mut out, "Tags", &joined, 400);
    }
    push_section(&mut out, "Description", &card.description, 3_000);
    push_section(&mut out, "Personality", &card.personality, 1_200);
    push_section(&mut out, "Scenario", &card.scenario, 1_200);
    push_section(&mut out, "Greeting", &card.first_mes, MAX_FIRST_MES_BYTES);
    out
}

pub(super) fn profile_hash(card: &card::Card) -> i64 {
    fnv1a_hash(&profile_text(card), card)
}

/// Stable 64-bit FNV-1a hash of the indexed card profile so embedding and AI
/// tag caches invalidate when card text or tags change.
fn fnv1a_hash(profile: &str, card: &card::Card) -> i64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in profile.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    for tag in &card.tags {
        for byte in tag.as_bytes() {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    }
    hash as i64
}
