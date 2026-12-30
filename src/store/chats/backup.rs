use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::Path;
use std::time::Duration;

use jiff::tz::TimeZone;
use sha2::{Digest, Sha256};

use crate::format::chat::{Chat, Timestamp};
use crate::store::chats::folder::{ChatError, Chats, Folder};
use crate::store::chats::revision::Revision;
use crate::store::data_dir::{DataDir, DataDirError, Kind};

/// `CHAT_BACKUPS_PREFIX`, the start of every chat backup's file name.
const PREFIX: &str = "chat_";

/// The width of the `YYYYMMDD-HHMMSS` that [`backup_time`] writes.
const STAMP_WIDTH: usize = 15;

/// How many hex digits of the name's digest a key carries.
const HASH_DIGITS: usize = 8;

/// The longest key that leaves room for the prefix, the timestamp and the
/// extension in a file name of 255 bytes.
const KEY_BYTES: usize = 255 - PREFIX.len() - "_".len() - STAMP_WIDTH - ".jsonl".len();

/// One backup file kept for a character, newest first.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BackupEntry {
    /// The backup's file name under `backups/`, such as
    /// `chat_mira_20260105-090307.jsonl`.
    pub name: String,
    /// The `YYYYMMDD-HHMMSS` timestamp parsed from the file name, when present.
    pub stamp: Option<String>,
    /// The file's size in bytes.
    pub size: u64,
}

/// What SillyTavern's `backups.chat` and `backups.common.numberOfBackups`
/// config keys decide, with the defaults of its `default/config.yaml`
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/default/config.yaml#L214>).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Backups {
    /// `backups.chat.enabled`: whether a save writes a backup at all.
    pub enabled: bool,
    /// `backups.chat.checkIntegrity`: whether a save checks that the file on
    /// disk is the one the chat was read from.
    pub check_integrity: bool,
    /// `backups.common.numberOfBackups`: how many backups one character keeps.
    /// SillyTavern backs a chat up under its character's name, so this is the
    /// count per character rather than per chat.
    pub total_per_card: usize,
    /// `backups.chat.maxTotalBackups`: how many chat backups the folder keeps
    /// in all, or `None` for its default of `-1`, which keeps every one.
    pub total: Option<usize>,
    /// `backups.chat.throttleInterval`: how long after a backup the next save
    /// of the same character writes none.
    pub throttle: Duration,
}

impl Default for Backups {
    fn default() -> Self {
        Self {
            enabled: true,
            check_integrity: true,
            total_per_card: 50,
            total: None,
            throttle: Duration::from_millis(10_000),
        }
    }
}

/// `when` in local time, as SillyTavern's `generateTimestamp()` writes it into
/// a backup's file name: `20260105-090307`
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/util.js#L578>).
/// A `when` outside the years a calendar holds reads as the Unix epoch.
#[must_use]
pub fn backup_time(when: Timestamp) -> String {
    let local = jiff::Timestamp::from_millisecond(when.unix_millis())
        .unwrap_or_default()
        .to_zoned_datetime(TimeZone::system());
    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}",
        local.year(),
        local.month(),
        local.day(),
        local.hour(),
        local.minute(),
        local.second(),
    )
}

/// Writes `body` to `backups/chat_<key>_<timestamp>.jsonl` and drops the
/// oldest backups past the limits, as SillyTavern's `backupChat` does
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/chats.js#L58>).
/// `card` is the character the chat belongs to, which is the name SillyTavern
/// keys a backup by, so every chat of one character shares one quota.
pub(super) fn write(
    limits: Backups,
    data: &DataDir,
    card: &str,
    body: &str,
    when: Timestamp,
) -> Result<(), DataDirError> {
    let prefix = prefix_of(data, card)?;
    let named = format!("{prefix}{}.jsonl", backup_time(when));
    data.write(
        &data.file(Kind::Backups, &[named.as_str()])?,
        &mut body.as_bytes(),
    )?;
    let folder = data.path(Kind::Backups);
    let mut names = names(&folder)?;
    let of_card = |name: &str| backup_stamp(name, &prefix).is_some();
    prune(data, &folder, &mut names, of_card, limits.total_per_card)?;
    match limits.total {
        Some(total) => prune(
            data,
            &folder,
            &mut names,
            |name| name.starts_with(PREFIX),
            total,
        ),
        None => Ok(()),
    }
}

/// Lists every backup belonging to `card`, newest first.
pub(super) fn list(data: &DataDir, card: &str) -> Result<Vec<BackupEntry>, DataDirError> {
    let prefix = prefix_of(data, card)?;
    let folder = data.path(Kind::Backups);
    let read = match fs::read_dir(&folder) {
        Ok(read) => read,
        Err(source) if source.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => return Err(failed(&folder, source)),
    };
    let mut found = Vec::new();
    for entry in read {
        let entry = entry.map_err(|source| failed(&folder, source))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(stamp) = backup_stamp(&name, &prefix) else {
            continue;
        };
        let size = entry.metadata().map(|meta| meta.len()).unwrap_or(0);
        let stamp = Some(stamp.to_owned());
        found.push(BackupEntry { name, stamp, size });
    }
    found.sort_by(|a, b| b.stamp.cmp(&a.stamp).then_with(|| b.name.cmp(&a.name)));
    Ok(found)
}

/// Reads the JSONL content of backup `name` if it belongs to `card`.
pub(super) fn read(data: &DataDir, card: &str, name: &str) -> Result<Option<String>, DataDirError> {
    let prefix = prefix_of(data, card)?;
    if backup_stamp(name, &prefix).is_none() {
        return Ok(None);
    }
    let path = data.file(Kind::Backups, &[name])?;
    match fs::read(&path) {
        Ok(raw) => Ok(Some(String::from_utf8_lossy(&raw).into_owned())),
        Err(source) if source.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(failed(&path, source)),
    }
}

fn backup_stamp<'a>(name: &'a str, prefix: &str) -> Option<&'a str> {
    let tail = name.strip_prefix(prefix)?;
    let body = tail.strip_suffix(".jsonl")?;
    (body.len() == STAMP_WIDTH).then_some(())?;
    stamp_of(tail)
}

fn prefix_of(data: &DataDir, card: &str) -> Result<String, DataDirError> {
    let keyed = key(card, &sanitized(data, card)?);
    Ok(format!("{PREFIX}{keyed}_"))
}

impl Chats {
    /// Lists every backup written for `card`, newest first.
    pub fn backups(&self, card: &str) -> Result<Vec<BackupEntry>, ChatError> {
        Ok(list(&self.data, card)?)
    }

    /// Restores a character backup as a new chat file, leaving existing chats
    /// untouched.
    pub fn restore_backup(
        &self,
        card: &str,
        backup_name: &str,
        target: Option<&str>,
        now: Timestamp,
    ) -> Result<(String, Revision), ChatError> {
        let raw = read(&self.data, card, backup_name)?
            .ok_or_else(|| ChatError::NoBackup(backup_name.to_owned()))?;
        let held = Chat::parse(&raw);
        let fallback = format!("{card} - Restored {}", backup_time(now));
        let desired = target
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .unwrap_or(&fallback);
        let _writing = self.writing();
        let chosen = self.free_backup_name(Folder::Card(card), desired)?;
        let path = self.path(Folder::Card(card), &chosen)?;
        let body = held.render();
        self.data.write(&path, &mut body.as_bytes())?;
        Ok((chosen, Revision::of(body.as_bytes())))
    }

    fn free_backup_name(&self, folder: Folder<'_>, base: &str) -> Result<String, ChatError> {
        if !self.path(folder, base)?.exists() {
            return Ok(base.to_owned());
        }
        for n in 2usize.. {
            let candidate = format!("{base} ({n})");
            if !self.path(folder, &candidate)?.exists() {
                return Ok(candidate);
            }
        }
        Err(ChatError::Taken(base.to_owned()))
    }
}

/// `name` as SillyTavern's `sanitize-filename` leaves it, which is what
/// [`DataDir`] applies to every name it turns into a path.
fn sanitized(data: &DataDir, name: &str) -> Result<String, DataDirError> {
    let path = data.file(Kind::Backups, &[name])?;
    path.file_name()
        .map(|safe| safe.to_string_lossy().into_owned())
        .ok_or_else(|| DataDirError::Name(name.to_owned()))
}

/// The key SillyTavern's `getBackupKey` gives one character's backups: the
/// sanitized name with every UTF-16 unit but an ASCII letter or digit turned
/// into `_`, lowercased, and the start of the raw name's SHA-256 behind it
/// when the name holds anything outside printable ASCII, so that two such
/// names keep their own quotas. A key too long for a file name is cut, with the
/// same digest behind it
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/chats.js#L41>).
fn key(name: &str, sanitized: &str) -> String {
    let folded: String = sanitized
        .encode_utf16()
        .map(|unit| match u8::try_from(unit) {
            Ok(byte) if byte.is_ascii_alphanumeric() => char::from(byte.to_ascii_lowercase()),
            _ => '_',
        })
        .collect();
    let printable = name
        .chars()
        .all(|letter| ('\u{20}'..='\u{7e}').contains(&letter));
    if printable && folded.len() <= KEY_BYTES {
        return folded;
    }
    let digest = Sha256::digest(name.as_bytes());
    let hash: String = digest
        .iter()
        .take(HASH_DIGITS / 2)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let kept = folded.len().min(KEY_BYTES - HASH_DIGITS - 1);
    format!("{}_{hash}", &folded[..kept])
}

/// Drops the oldest of the files in `folder` whose name `counts` accepts until
/// `keep` are left, as SillyTavern's `removeOldBackups` does
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/util.js#L519>).
///
/// Age comes from the timestamp in the name rather than the file's own last
/// change, so that backups written in one second still drop oldest first, and
/// so that the folder-wide limit compares backups of different characters by
/// the moment each was taken. A name that carries no timestamp counts as the
/// oldest of all.
fn prune(
    data: &DataDir,
    folder: &Path,
    names: &mut Vec<String>,
    counts: impl Fn(&str) -> bool,
    keep: usize,
) -> Result<(), DataDirError> {
    let mut found: Vec<(Option<&str>, &str)> = names
        .iter()
        .filter(|name| counts(name))
        .map(|name| (stamp_of(name), name.as_str()))
        .collect();
    if found.len() <= keep {
        return Ok(());
    }
    found.sort_unstable();
    let mut dropped = HashSet::new();
    for (_, name) in &found[..found.len() - keep] {
        data.remove_file(&folder.join(name))?;
        dropped.insert((*name).to_owned());
    }
    names.retain(|name| !dropped.contains(name));
    Ok(())
}

/// The names of the files in `folder`, or none when there is no such folder.
fn names(folder: &Path) -> Result<Vec<String>, DataDirError> {
    let read = match fs::read_dir(folder) {
        Ok(read) => read,
        Err(source) if source.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => return Err(failed(folder, source)),
    };
    let mut found = Vec::new();
    for entry in read {
        let entry = entry.map_err(|source| failed(folder, source))?;
        found.push(entry.file_name().to_string_lossy().into_owned());
    }
    Ok(found)
}

/// The `YYYYMMDD-HHMMSS` a backup's file name ends in.
fn stamp_of(name: &str) -> Option<&str> {
    let body = name.strip_suffix(".jsonl")?;
    let stamp = body.get(body.len().checked_sub(STAMP_WIDTH)?..)?;
    let (day, clock) = stamp.split_once('-')?;
    let digits =
        |text: &str, width| text.len() == width && text.bytes().all(|byte| byte.is_ascii_digit());
    (digits(day, 8) && digits(clock, 6)).then_some(stamp)
}

fn failed(path: &Path, source: io::Error) -> DataDirError {
    DataDirError::Io {
        path: path.to_path_buf(),
        source,
    }
}
