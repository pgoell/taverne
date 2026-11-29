use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde_json::Value;

use super::backup::{self, Backups};
use super::info::{self, ChatInfo};
use crate::format::chat::{Chat, Timestamp, is_truthy};
use crate::store::data_dir::{DataDir, DataDirError, Kind};

/// Why an operation on a character's chats turned out wrong.
#[derive(Debug, thiserror::Error)]
pub enum ChatError {
    #[error(transparent)]
    Data(#[from] DataDirError),
    #[error("the chat {0:?} is not the one that was read from disk")]
    Integrity(String),
    #[error("the character has no chat {0:?}")]
    Missing(String),
    #[error("the character already has a chat {0:?}")]
    Taken(String),
    #[error("the chat {0:?} holds no header line to set that on")]
    NoHeader(String),
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
}

/// Whether a save first checks that the file on disk is the one the chat was
/// read from. SillyTavern's `/api/chats/save` sends this as the `force` flag
/// its UI sets once the user has confirmed the overwrite
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/chats.js#L545>).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Overwrite {
    /// Refuse the save when the stored integrity differs from the one the chat
    /// carries, so that a second program or a second tab cannot be overwritten
    /// without knowing.
    Checked,
    /// Write over whatever is there.
    Forced,
}

/// The `chats` folder of a data folder: one subfolder per character, holding
/// that character's `.jsonl` chats. Every operation leaves the folder, and
/// `backups/`, as SillyTavern's `src/endpoints/chats.js` leaves them, so
/// SillyTavern and taverne can work on the same data folder
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/chats.js>).
///
/// Group chats, import from other tools and search are not here.
#[derive(Debug)]
pub struct Chats {
    data: DataDir,
    limits: Backups,
    backed_up: Mutex<HashMap<String, Timestamp>>,
}

impl Chats {
    /// The chats of `data`, backed up on SillyTavern's own schedule.
    #[must_use]
    pub fn new(data: DataDir) -> Self {
        Self::with_backups(data, Backups::default())
    }

    /// The chats of `data`, backed up as `limits` says.
    #[must_use]
    pub fn with_backups(data: DataDir, limits: Backups) -> Self {
        Self {
            data,
            limits,
            backed_up: Mutex::new(HashMap::new()),
        }
    }

    /// Every chat of the character whose card is `<card>.png`, sorted by file
    /// name. A character that was never chatted with has no chats folder, and
    /// no chats, where SillyTavern answers its UI with an error instead. A
    /// chat deleted while the list is being read is left out, as it is there.
    pub fn list(&self, card: &str) -> Result<Vec<ChatInfo>, ChatError> {
        let mut found = Vec::new();
        for path in self.data.chats(card)? {
            match ChatInfo::read(&path) {
                Ok(info) => found.push(info),
                Err(source) if source.kind() == io::ErrorKind::NotFound => (),
                Err(source) => return Err(ChatError::Io { path, source }),
            }
        }
        Ok(found)
    }

    /// The chat `chats/<card>/<chat>.jsonl` holds. An empty file reads as a
    /// chat with no header and no message, as SillyTavern's `getChatData`
    /// reads it, but a file that is not there is an error rather than that
    /// same empty chat.
    pub fn read(&self, card: &str, chat: &str) -> Result<Chat, ChatError> {
        let path = self.path(card, chat)?;
        let raw = fs::read(&path).map_err(|source| failed(&path, chat, source))?;
        Ok(Chat::parse(&String::from_utf8_lossy(&raw)))
    }

    /// Writes `held` to `chats/<card>/<chat>.jsonl` and backs it up, as
    /// SillyTavern's `trySaveChat` does
    /// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/chats.js#L525>).
    /// The file holds one JSON object per line with no newline at the end,
    /// which is what `chatData.map(JSON.stringify).join('\n')` writes.
    ///
    /// With [`Overwrite::Checked`] and a chat whose header names an integrity,
    /// a file on disk that names a different one is left untouched and the
    /// save fails with [`ChatError::Integrity`].
    ///
    /// `now` is the moment the backup is named and throttled by. A backup that
    /// cannot be written does not fail the save, since the chat itself is
    /// already on disk, which is how SillyTavern treats it.
    pub fn save(
        &self,
        card: &str,
        chat: &str,
        held: &Chat,
        overwrite: Overwrite,
        now: Timestamp,
    ) -> Result<(), ChatError> {
        let path = self.path(card, chat)?;
        if overwrite == Overwrite::Checked && self.changed(&path, held)? {
            return Err(ChatError::Integrity(chat.to_owned()));
        }
        let body = held.render();
        self.data.write(&path, &mut body.as_bytes())?;
        self.back_up(card, &body, now);
        Ok(())
    }

    /// Renames `<from>.jsonl` to `<to>.jsonl` and answers the name the file
    /// ended up with, which is `to` once it is safe to put in a path. Fails
    /// when there is no such chat, or when the new name is taken. The rename
    /// is one step, where SillyTavern copies and then unlinks, so a run that
    /// stops halfway leaves one file rather than two.
    pub fn rename(&self, card: &str, from: &str, to: &str) -> Result<String, ChatError> {
        let old = self.path(card, from)?;
        let new = self.path(card, to)?;
        if !old.is_file() {
            return Err(ChatError::Missing(from.to_owned()));
        }
        if new.exists() {
            return Err(ChatError::Taken(to.to_owned()));
        }
        fs::rename(&old, &new).map_err(|source| ChatError::Io { path: old, source })?;
        Ok(new
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned())
    }

    /// Removes `<chat>.jsonl`. Fails when there is no such chat.
    pub fn delete(&self, card: &str, chat: &str) -> Result<(), ChatError> {
        let path = self.path(card, chat)?;
        fs::remove_file(&path).map_err(|source| failed(&path, chat, source))
    }

    /// Puts `value` in the chat's `chat_metadata` under `key`, or takes the
    /// key out when there is no value. The whole file is read and written back
    /// through [`Chat::render`], so the messages, their order and the escapes
    /// SillyTavern wrote reach the file unchanged. Fails with
    /// [`ChatError::NoHeader`] when the file holds no header line.
    pub fn set_metadata(
        &self,
        card: &str,
        chat: &str,
        key: &str,
        value: Option<Value>,
    ) -> Result<(), ChatError> {
        let mut held = self.read(card, chat)?;
        if !held.set_metadata(key, value) {
            return Err(ChatError::NoHeader(chat.to_owned()));
        }
        let path = self.path(card, chat)?;
        self.data.write(&path, &mut held.render().as_bytes())?;
        Ok(())
    }

    /// The chat as plain text, as SillyTavern's `/api/chats/export` writes it
    /// for any format but `jsonl`: `<name>: <text>` per message, one blank
    /// line apart, leaving out the messages it keeps out of the prompt
    /// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/chats.js#L719>).
    /// A message whose `extra.display_text` holds something shows that instead
    /// of its own text, and a CRLF inside a message becomes a newline.
    pub fn export(&self, card: &str, chat: &str) -> Result<String, ChatError> {
        Ok(as_text(&self.read(card, chat)?))
    }

    fn changed(&self, path: &Path, held: &Chat) -> Result<bool, ChatError> {
        if !self.limits.check_integrity {
            return Ok(false);
        }
        let Some(slug) = integrity_of(held) else {
            return Ok(false);
        };
        let intact = info::intact(path, slug).map_err(|source| ChatError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        Ok(!intact)
    }

    /// Writes the backup SillyTavern's throttled `backupChat` writes. Its
    /// throttle fires once more at the end of the interval, which takes a
    /// timer; here a save inside the interval writes no backup and the next
    /// save past it does.
    ///
    /// The lock stays held across the write, because the folder-wide limit
    /// reads and removes the backups of every character, so two saves at once
    /// must not prune together.
    fn back_up(&self, card: &str, body: &str, now: Timestamp) {
        if !self.limits.enabled {
            return;
        }
        let throttle = i64::try_from(self.limits.throttle.as_millis()).unwrap_or(i64::MAX);
        let mut written = self
            .backed_up
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let soon = written
            .get(card)
            .is_some_and(|last| now.unix_millis().saturating_sub(last.unix_millis()) < throttle);
        if soon {
            return;
        }
        written.insert(card.to_owned(), now);
        drop(backup::write(self.limits, &self.data, card, body, now));
    }

    fn path(&self, card: &str, chat: &str) -> Result<PathBuf, ChatError> {
        let named = format!("{chat}.jsonl");
        Ok(self.data.file(Kind::Chats, &[card, named.as_str()])?)
    }
}

/// The `chat_metadata.integrity` SillyTavern's `trySaveChat` reads off the
/// header line. A chat whose header names none turns the check off, as it does
/// there.
fn integrity_of(held: &Chat) -> Option<&Value> {
    held.header()?
        .metadata()?
        .get("integrity")
        .filter(|slug| is_truthy(slug))
}

fn as_text(held: &Chat) -> String {
    let mut text = String::new();
    for message in held.messages() {
        if message.hidden() || message.text().is_empty() {
            continue;
        }
        let shown = message
            .extra()
            .and_then(|extra| extra.get("display_text"))
            .and_then(Value::as_str)
            .filter(|display| !display.is_empty())
            .unwrap_or_else(|| message.text());
        text.push_str(message.speaker().name());
        text.push_str(": ");
        text.push_str(&shown.replace("\r\n", "\n"));
        text.push_str("\n\n");
    }
    text
}

fn failed(path: &Path, chat: &str, source: io::Error) -> ChatError {
    match source.kind() {
        io::ErrorKind::NotFound => ChatError::Missing(chat.to_owned()),
        _ => ChatError::Io {
            path: path.to_path_buf(),
            source,
        },
    }
}
