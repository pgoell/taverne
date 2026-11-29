use std::fs::{self, File};
use std::path::PathBuf;

use taverne::format::chat::{Chat, Timestamp};
use taverne::store::chats::{Backups, Chats};
use taverne::store::data_dir::{DataDir, Kind};

use crate::Scratch;

mod backups;
mod groups;
mod list;
mod rename;
mod save;

/// The character the fixture chats belong to.
pub const CARD: &str = "Ada";

/// The chats SillyTavern 1.19.0 writes, each produced by its own
/// serialization, `chatData.map(m => JSON.stringify(m)).join('\n')` written as
/// UTF-8, so a byte for byte comparison against one is a comparison against
/// SillyTavern.
pub const GREETING: &str = include_str!("sillytavern/greeting.jsonl");
/// A chat whose header names no `chat_metadata.integrity`, as a chat written
/// before SillyTavern had the check does, and whose `send_date` is a number.
pub const LEGACY: &str = include_str!("sillytavern/legacy.jsonl");
/// A chat holding a lone surrogate escape, an astral character and a tab.
pub const ESCAPES: &str = include_str!("sillytavern/escapes.jsonl");

/// The chats of [`CARD`] and their file names.
pub const FIXTURES: [(&str, &str); 3] = [
    ("escapes", ESCAPES),
    ("greeting", GREETING),
    ("legacy", LEGACY),
];

/// The moments the fixture messages carry, as `Date.parse` reads their
/// `send_date`.
pub const SENT: [i64; 4] = [
    1_767_603_787_042,
    1_767_603_851_500,
    1_767_603_852_000,
    1_767_603_900_000,
];

/// A data folder holding [`CARD`]'s fixture chats, removed when it drops.
pub struct Fixture {
    _scratch: Scratch,
    data: DataDir,
}

impl Fixture {
    pub fn new(label: &str) -> Self {
        let scratch = Scratch::new(label);
        let data = scratch.open();
        let folder = data.file(Kind::Chats, &[CARD]).expect("a chats folder");
        fs::create_dir_all(&folder).expect("the chats folder is made");
        for (name, text) in FIXTURES {
            fs::write(folder.join(format!("{name}.jsonl")), text).expect("a fixture chat");
        }
        Self {
            _scratch: scratch,
            data,
        }
    }

    /// A store that backs up as SillyTavern's own config does.
    pub fn chats(&self) -> Chats {
        Chats::new(self.data.clone())
    }

    /// A store that backs up as `limits` says.
    pub fn limited(&self, limits: Backups) -> Chats {
        Chats::with_backups(self.data.clone(), limits)
    }

    /// Where `chat` of [`CARD`] is stored.
    pub fn path(&self, chat: &str) -> PathBuf {
        self.file(CARD, chat)
    }

    /// Where `chat` of `card` is stored.
    pub fn file(&self, card: &str, chat: &str) -> PathBuf {
        let named = format!("{chat}.jsonl");
        self.data
            .file(Kind::Chats, &[card, named.as_str()])
            .expect("a chat path")
    }

    /// Where `card`'s chats are stored.
    pub fn folder(&self, card: &str) -> PathBuf {
        self.data
            .file(Kind::Chats, &[card])
            .expect("a chats folder")
    }

    /// The `backups` folder, which is empty until a save fills it.
    pub fn backups(&self) -> PathBuf {
        self.data.path(Kind::Backups)
    }

    /// Writes `text` as `chat`, as another program or another tab would.
    pub fn store(&self, chat: &str, text: &str) {
        fs::write(self.path(chat), text).expect("a chat is written");
    }

    /// What `chat` of [`CARD`] holds on disk.
    pub fn stored(&self, chat: &str) -> String {
        self.stored_at(CARD, chat)
    }

    /// What `chat` of `card` holds on disk.
    pub fn stored_at(&self, card: &str, chat: &str) -> String {
        fs::read_to_string(self.file(card, chat)).expect("the chat is readable")
    }
}

/// The file names in `folder`, sorted, or none when it was never made.
pub fn kept(folder: &std::path::Path) -> Vec<String> {
    if folder.is_dir() {
        crate::names(folder)
    } else {
        Vec::new()
    }
}

/// `text` with every digit turned into `d`, so a test can say what a stamp
/// looks like without saying which zone the clock ran in.
pub fn shape_of(text: &str) -> String {
    text.chars()
        .map(|letter| if letter.is_ascii_digit() { 'd' } else { letter })
        .collect()
}

/// Sets `chat`'s last change, so that a test can say what a list shows for a
/// chat that names no date of its own.
pub fn touch(path: &std::path::Path, when: Timestamp) {
    let millis = u64::try_from(when.unix_millis()).expect("a moment after the epoch");
    let at = std::time::UNIX_EPOCH + std::time::Duration::from_millis(millis);
    File::options()
        .write(true)
        .open(path)
        .expect("the chat opens")
        .set_modified(at)
        .expect("the clock is set");
}

/// The header of `text`, which is a chat's first line.
pub fn header_of(text: &str) -> Chat {
    Chat::parse(text.split('\n').next().expect("a first line"))
}
