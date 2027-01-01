use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde_json::Value;

use super::backup::{self, Backups};
use super::info::{self, ChatInfo};
use super::revision::Revision;
use crate::format::chat::{Chat, Timestamp, is_truthy, readable};
use crate::format::import::ImportError;
use crate::store::data_dir::{DataDir, DataDirError, Kind};
use crate::store::settings::secrets;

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
    #[error("the chat {0:?} changed since it was read; read it again")]
    Stale(String),
    #[error("the chat {0:?} holds no header line to set that on")]
    NoHeader(String),
    #[error("the chat has no message {0}")]
    NoMessage(usize),
    #[error("message {0} has no such swipe, or is not one SillyTavern swipes")]
    NoSwipe(usize),
    #[error("the card has no greeting {0}")]
    NoGreeting(usize),
    #[error("the character has no backup {0:?}")]
    NoBackup(String),
    #[error(transparent)]
    Import(#[from] ImportError),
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

/// Which folder a chat lives in.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Folder<'a> {
    /// `chats/<card>`, the chats of the character whose card is `<card>.png`.
    Card(&'a str),
    /// `group chats`, where the chats of every group lie side by side, each
    /// named in the `chats` of the group it belongs to.
    Group,
}

impl<'a> From<&'a str> for Folder<'a> {
    fn from(card: &'a str) -> Self {
        Self::Card(card)
    }
}

impl Folder<'_> {
    /// The name SillyTavern backs a chat of this folder up under: the card, or
    /// for a group chat the chat itself, as `/api/chats/group/save` passes it
    /// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/chats.js#L922>).
    pub(super) fn backup_name<'b>(&'b self, chat: &'b str) -> &'b str {
        match self {
            Self::Card(card) => card,
            Self::Group => chat,
        }
    }
}

/// The chats of a data folder: the `chats` folder, with one subfolder per
/// character holding that character's `.jsonl` chats, and the `group chats`
/// folder. Every operation leaves the folder, and
/// `backups/`, as SillyTavern's `src/endpoints/chats.js` leaves them, so
/// SillyTavern and taverne can work on the same data folder
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/chats.js>).
///
/// Search is not here.
#[derive(Debug)]
pub struct Chats {
    pub(super) data: DataDir,
    limits: Backups,
    writing: Mutex<BackedUp>,
}

pub(super) type BackedUp = HashMap<String, Timestamp>;

/// A chat as [`Chats::open`] read it, with the revision a change to it names.
#[derive(Debug)]
pub struct Opened {
    pub chat: Chat,
    pub revision: Revision,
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
            writing: Mutex::default(),
        }
    }

    /// Every chat of `folder`, sorted by file name: for [`Folder::Group`] the
    /// chats of every group. A character that was never chatted with has no
    /// chats folder, and no chats, where SillyTavern answers its UI with an error instead. A
    /// chat deleted while the list is being read is left out, as it is there.
    pub fn list<'a>(&self, folder: impl Into<Folder<'a>>) -> Result<Vec<ChatInfo>, ChatError> {
        let paths = match folder.into() {
            Folder::Card(card) => self.data.chats(card)?,
            Folder::Group => self.data.files(Kind::GroupChats, "jsonl")?,
        };
        let mut found = Vec::new();
        for path in paths {
            match ChatInfo::read(&path) {
                Ok(info) => found.push(info),
                Err(source) if source.kind() == io::ErrorKind::NotFound => (),
                Err(source) => return Err(ChatError::Io { path, source }),
            }
        }
        Ok(found)
    }

    /// The chat `<chat>.jsonl` of `folder` holds. An empty file reads as a
    /// chat with no header and no message, as SillyTavern's `getChatData`
    /// reads it, but a file that is not there is an error rather than that
    /// same empty chat.
    pub fn read<'a>(&self, folder: impl Into<Folder<'a>>, chat: &str) -> Result<Chat, ChatError> {
        let path = self.path(folder.into(), chat)?;
        let raw = read_bytes(&path, chat)?;
        Ok(Chat::parse(&String::from_utf8_lossy(&raw)))
    }

    /// The chat, as [`Self::read`] reads it, and its revision.
    pub fn open<'a>(&self, folder: impl Into<Folder<'a>>, chat: &str) -> Result<Opened, ChatError> {
        let path = self.path(folder.into(), chat)?;
        let raw = read_bytes(&path, chat)?;
        Ok(Opened {
            chat: Chat::parse(&String::from_utf8_lossy(&raw)),
            revision: Revision::of(&raw),
        })
    }

    /// Reads the chat, hands it to `edit`, writes it back and backs it up,
    /// and answers what `edit` answered with the chat's new revision. No other
    /// change through this store runs in between.
    ///
    /// Fails with [`ChatError::Stale`], and writes nothing, when the file is
    /// no longer at revision `seen`; and writes nothing when `edit` fails. A
    /// header gets a fresh `chat_metadata.integrity`, so that a SillyTavern
    /// tab that read the chat before this change is asked before it overwrites
    /// it, as SillyTavern's `checkChatIntegrity` asks.
    pub fn change<'a, T>(
        &self,
        folder: impl Into<Folder<'a>>,
        chat: &str,
        seen: &Revision,
        now: Timestamp,
        edit: impl FnOnce(&mut Chat) -> Result<T, ChatError>,
    ) -> Result<(T, Revision), ChatError> {
        let mut writing = self.writing();
        let folder = folder.into();
        let path = self.path(folder, chat)?;
        let mut held = self.checked(&path, chat, seen)?;
        let answer = edit(&mut held)?;
        let _has_header = held.set_metadata("integrity", Some(secrets::id().into()));
        let body = held.render();
        self.data.write(&path, &mut body.as_bytes())?;
        self.back_up(&mut writing, folder.backup_name(chat), &body, now);
        Ok((answer, Revision::of(body.as_bytes())))
    }

    /// Writes `held` to `<chat>.jsonl` of `folder` and backs it up, as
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
    pub fn save<'a>(
        &self,
        folder: impl Into<Folder<'a>>,
        chat: &str,
        held: &Chat,
        overwrite: Overwrite,
        now: Timestamp,
    ) -> Result<(), ChatError> {
        let mut writing = self.writing();
        let folder = folder.into();
        let path = self.path(folder, chat)?;
        if overwrite == Overwrite::Checked {
            if self.changed(&path, held)? {
                return Err(ChatError::Integrity(chat.to_owned()));
            }
            if let Ok(raw) = fs::read(&path) {
                parse_mutable(&path, &raw)?;
            }
        }
        let body = held.render();
        self.data.write(&path, &mut body.as_bytes())?;
        self.back_up(&mut writing, folder.backup_name(chat), &body, now);
        Ok(())
    }

    /// Renames `<from>.jsonl` to `<to>.jsonl` and answers the name the file
    /// ended up with, which is `to` once it is safe to put in a path. Fails
    /// when there is no such chat, or when the new name is taken. The rename
    /// is one step, where SillyTavern copies and then unlinks, so a run that
    /// stops halfway leaves one file rather than two.
    pub fn rename<'a>(
        &self,
        folder: impl Into<Folder<'a>>,
        from: &str,
        to: &str,
    ) -> Result<String, ChatError> {
        let _writing = self.writing();
        self.renamed(folder.into(), from, to)
    }

    /// [`Self::rename`], when the chat is still at revision `seen`.
    pub fn rename_seen<'a>(
        &self,
        folder: impl Into<Folder<'a>>,
        from: &str,
        to: &str,
        seen: &Revision,
    ) -> Result<String, ChatError> {
        let _writing = self.writing();
        let folder = folder.into();
        self.verify_revision(&self.path(folder, from)?, from, seen)?;
        self.renamed(folder, from, to)
    }

    fn renamed(&self, folder: Folder<'_>, from: &str, to: &str) -> Result<String, ChatError> {
        let old = self.path(folder, from)?;
        let new = self.path(folder, to)?;
        if !old.is_file() {
            return Err(ChatError::Missing(from.to_owned()));
        }
        if new.exists() {
            return Err(ChatError::Taken(to.to_owned()));
        }
        self.data.rename(&old, &new)?;
        Ok(stem_of(&new))
    }

    /// Removes `<chat>.jsonl`. Fails when there is no such chat.
    pub fn delete<'a>(&self, folder: impl Into<Folder<'a>>, chat: &str) -> Result<(), ChatError> {
        let _writing = self.writing();
        let path = self.path(folder.into(), chat)?;
        self.remove_chat(&path, chat)
    }

    /// [`Self::delete`], when the chat is still at revision `seen`.
    pub fn delete_seen<'a>(
        &self,
        folder: impl Into<Folder<'a>>,
        chat: &str,
        seen: &Revision,
    ) -> Result<(), ChatError> {
        let _writing = self.writing();
        let path = self.path(folder.into(), chat)?;
        self.verify_revision(&path, chat, seen)?;
        self.remove_chat(&path, chat)
    }

    fn remove_chat(&self, path: &Path, chat: &str) -> Result<(), ChatError> {
        self.data.remove_file(path).map_err(|error| {
            if error.is_not_found() {
                ChatError::Missing(chat.to_owned())
            } else {
                error.into()
            }
        })
    }

    /// Puts `value` in the chat's `chat_metadata` under `key`, or takes the
    /// key out when there is no value. The whole file is read and written back
    /// through [`Chat::render`], so the messages, their order and the escapes
    /// SillyTavern wrote reach the file unchanged. Fails with
    /// [`ChatError::NoHeader`] when the file holds no header line.
    pub fn set_metadata<'a>(
        &self,
        folder: impl Into<Folder<'a>>,
        chat: &str,
        key: &str,
        value: Option<Value>,
    ) -> Result<(), ChatError> {
        let _writing = self.writing();
        let path = self.path(folder.into(), chat)?;
        let mut held = parse_mutable(&path, &read_bytes(&path, chat)?)?;
        if !held.set_metadata(key, value) {
            return Err(ChatError::NoHeader(chat.to_owned()));
        }
        self.data.write(&path, &mut held.render().as_bytes())?;
        Ok(())
    }

    /// Sets one `chat_metadata` key to what `edit` makes of the value the file
    /// holds now, under the same lock as every other write, so a change made
    /// between reading the chat and writing it is not lost. Returns `false`
    /// without writing if `edit` leaves the value unchanged.
    pub fn update_metadata<'a>(
        &self,
        folder: impl Into<Folder<'a>>,
        chat: &str,
        key: &str,
        edit: impl FnOnce(Option<&Value>) -> Option<Value>,
    ) -> Result<bool, ChatError> {
        let _writing = self.writing();
        let path = self.path(folder.into(), chat)?;
        let mut held = parse_mutable(&path, &read_bytes(&path, chat)?)?;
        let now = held
            .header()
            .and_then(|header| header.metadata())
            .and_then(|metadata| metadata.get(key));
        let value = edit(now);
        if now == value.as_ref() {
            return Ok(false);
        }
        if !held.set_metadata(key, value) {
            return Err(ChatError::NoHeader(chat.to_owned()));
        }
        self.data.write(&path, &mut held.render().as_bytes())?;
        Ok(true)
    }

    /// The chat as plain text, as SillyTavern's `/api/chats/export` writes it
    /// for any format but `jsonl`: `<name>: <text>` per message, one blank
    /// line apart, leaving out the messages it keeps out of the prompt
    /// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/chats.js#L719>).
    /// A message whose `extra.display_text` holds something shows that instead
    /// of its own text, a CRLF inside a message becomes a newline, and a lone
    /// surrogate becomes U+FFFD.
    pub fn export<'a>(
        &self,
        folder: impl Into<Folder<'a>>,
        chat: &str,
    ) -> Result<String, ChatError> {
        Ok(readable(&as_text(&self.read(folder, chat)?)))
    }

    /// Writes `body` as the new chat `<chat>.jsonl` of `folder`, and answers
    /// the name the file ended up with and its revision. Fails with
    /// [`ChatError::Taken`], and writes nothing, when that file is there. The
    /// caller holds [`Self::writing`].
    pub(super) fn put_new(
        &self,
        folder: Folder<'_>,
        chat: &str,
        body: &str,
    ) -> Result<(String, Revision), ChatError> {
        let path = self.path(folder, chat)?;
        if path.exists() {
            return Err(ChatError::Taken(chat.to_owned()));
        }
        self.data.write(&path, &mut body.as_bytes())?;
        Ok((stem_of(&path), Revision::of(body.as_bytes())))
    }

    /// The names of every chat of `folder`, as [`Self::path`] takes them.
    pub(super) fn names(&self, folder: Folder<'_>) -> Result<Vec<String>, ChatError> {
        let paths = match folder {
            Folder::Card(card) => self.data.chats(card)?,
            Folder::Group => self.data.files(Kind::GroupChats, "jsonl")?,
        };
        Ok(paths.iter().map(|path| stem_of(path)).collect())
    }

    /// Holds off every other write through this store, so that a read, its
    /// change and its write go together.
    pub(super) fn writing(&self) -> MutexGuard<'_, BackedUp> {
        self.writing.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The chat at `path`, when the file is still at revision `seen` and cleanly
    /// parseable without dropping bytes or lines.
    pub(super) fn checked(
        &self,
        path: &Path,
        chat: &str,
        seen: &Revision,
    ) -> Result<Chat, ChatError> {
        let raw = self.verify_revision(path, chat, seen)?;
        parse_mutable(path, &raw)
    }

    fn verify_revision(
        &self,
        path: &Path,
        chat: &str,
        seen: &Revision,
    ) -> Result<Vec<u8>, ChatError> {
        let raw = read_bytes(path, chat)?;
        if Revision::of(&raw) != *seen {
            return Err(ChatError::Stale(chat.to_owned()));
        }
        Ok(raw)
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
    pub(super) fn back_up(&self, backed_up: &mut BackedUp, card: &str, body: &str, now: Timestamp) {
        if !self.limits.enabled {
            return;
        }
        let throttle = i64::try_from(self.limits.throttle.as_millis()).unwrap_or(i64::MAX);
        let soon = backed_up
            .get(card)
            .is_some_and(|last| now.unix_millis().saturating_sub(last.unix_millis()) < throttle);
        if soon {
            return;
        }
        backed_up.insert(card.to_owned(), now);
        drop(backup::write(self.limits, &self.data, card, body, now));
    }

    pub(super) fn path(&self, folder: Folder<'_>, chat: &str) -> Result<PathBuf, ChatError> {
        let named = format!("{chat}.jsonl");
        Ok(match folder {
            Folder::Card(card) => self.data.file(Kind::Chats, &[card, named.as_str()])?,
            Folder::Group => self.data.file(Kind::GroupChats, &[named.as_str()])?,
        })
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

pub(super) fn stem_of(path: &Path) -> String {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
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

fn parse_mutable(path: &Path, raw: &[u8]) -> Result<Chat, ChatError> {
    let text = std::str::from_utf8(raw).map_err(|_| corrupt(path))?;
    Chat::parse_strict(text).ok_or_else(|| corrupt(path))
}

fn corrupt(path: &Path) -> ChatError {
    ChatError::Io {
        path: path.to_path_buf(),
        source: io::Error::new(
            io::ErrorKind::InvalidData,
            "the chat file holds invalid UTF-8, a malformed header, or unreadable lines",
        ),
    }
}

fn read_bytes(path: &Path, chat: &str) -> Result<Vec<u8>, ChatError> {
    fs::read(path).map_err(|source| match source.kind() {
        io::ErrorKind::NotFound => ChatError::Missing(chat.to_owned()),
        _ => ChatError::Io {
            path: path.to_path_buf(),
            source,
        },
    })
}
