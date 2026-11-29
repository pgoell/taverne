use std::fs;
use std::io;
use std::path::Path;
use std::time::Duration;

use jiff::tz::TimeZone;
use sha2::{Digest, Sha256};

use crate::format::chat::Timestamp;
use crate::store::data_dir::{DataDir, DataDirError, Kind};

/// `CHAT_BACKUPS_PREFIX`, the start of every chat backup's file name.
const PREFIX: &str = "chat_";

/// The width of the `YYYYMMDD-HHMMSS` that [`backup_time`] writes.
const STAMP_WIDTH: usize = 15;

/// How many hex digits of the name's digest a key carries.
const HASH_DIGITS: usize = 8;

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
    let keyed = key(card, &sanitized(data, card)?);
    let prefix = format!("{PREFIX}{keyed}_");
    let named = format!("{prefix}{}.jsonl", backup_time(when));
    data.write(
        &data.file(Kind::Backups, &[named.as_str()])?,
        &mut body.as_bytes(),
    )?;
    let folder = data.path(Kind::Backups);
    prune(&folder, &prefix, limits.total_per_card)?;
    match limits.total {
        Some(total) => prune(&folder, PREFIX, total),
        None => Ok(()),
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
/// names keep their own quotas
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/chats.js#L41>).
fn key(name: &str, sanitized: &str) -> String {
    let folded: String = sanitized
        .encode_utf16()
        .map(|unit| match u8::try_from(unit) {
            Ok(byte) if byte.is_ascii_alphanumeric() => char::from(byte.to_ascii_lowercase()),
            _ => '_',
        })
        .collect();
    if name
        .chars()
        .all(|letter| ('\u{20}'..='\u{7e}').contains(&letter))
    {
        return folded;
    }
    let digest = Sha256::digest(name.as_bytes());
    let hash: String = digest
        .iter()
        .take(HASH_DIGITS / 2)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("{folded}_{hash}")
}

/// Drops the oldest of the files in `folder` whose name starts with `prefix`
/// until `keep` are left, as SillyTavern's `removeOldBackups` does
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/util.js#L519>).
///
/// Age comes from the timestamp in the name rather than the file's own last
/// change, so that backups written in one second still drop oldest first, and
/// so that the folder-wide limit compares backups of different characters by
/// the moment each was taken. A name that carries no timestamp counts as the
/// oldest of all.
fn prune(folder: &Path, prefix: &str, keep: usize) -> Result<(), DataDirError> {
    let read = match fs::read_dir(folder) {
        Ok(read) => read,
        Err(source) if source.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(source) => return Err(failed(folder, source)),
    };
    let mut found = Vec::new();
    for entry in read {
        let name = entry
            .map_err(|source| failed(folder, source))?
            .file_name()
            .to_string_lossy()
            .into_owned();
        if name.starts_with(prefix) {
            found.push((stamp_of(&name).map(str::to_owned), name));
        }
    }
    if found.len() <= keep {
        return Ok(());
    }
    found.sort();
    for (_, name) in &found[..found.len() - keep] {
        let path = folder.join(name);
        fs::remove_file(&path).map_err(|source| failed(&path, source))?;
    }
    Ok(())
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
