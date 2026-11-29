//! The Data Bank: the files a chat draws on besides its messages, kept where
//! SillyTavern's `public/scripts/chats.js` keeps them. The global ones are
//! `extension_settings.attachments`, a character's are
//! `extension_settings.character_attachments[avatar]`, a chat's are its
//! `chat_metadata.attachments`, and `extension_settings.disabled_attachments`
//! switches any of them off by URL
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/chats.js>).

use serde_json::{Map, Value};

use crate::store::settings::file::Settings as File;

/// `chat_metadata.attachments`.
pub const CHAT_KEY: &str = "attachments";

const DISABLED: [&str; 2] = ["extension_settings", "disabled_attachments"];

/// Where in `settings.json` a list of the Data Bank is kept.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Shelf<'a> {
    /// The files every chat draws on.
    Global,
    /// The files every chat with the card of this avatar draws on.
    Character(&'a str),
}

impl Shelf<'_> {
    fn path(&self) -> Vec<&str> {
        match self {
            Self::Global => vec!["extension_settings", "attachments"],
            Self::Character(avatar) => vec!["extension_settings", "character_attachments", avatar],
        }
    }

    /// The entries this shelf holds, as SillyTavern writes them:
    /// `{url, size, name, created}`.
    pub fn entries(&self, settings: &File) -> Vec<Value> {
        listed(settings.at(&self.path()))
    }

    /// Puts `entry` on the shelf, in place of one with its URL.
    pub fn add(&self, settings: &mut File, entry: Value) {
        let list = added(settings.at(&self.path()), entry);
        settings.set(&self.path(), list);
    }

    /// Takes the entry of `url` off the shelf, and off the disabled list, and
    /// answers whether the shelf held it.
    pub fn remove(&self, settings: &mut File, url: &str) -> bool {
        let (list, found) = removed(settings.at(&self.path()), url);
        if found {
            settings.set(&self.path(), list);
            set_disabled(settings, url, false);
        }
        found
    }
}

/// The URLs `extension_settings.disabled_attachments` switches off.
pub fn disabled(settings: &File) -> Vec<String> {
    settings
        .at(&DISABLED)
        .and_then(Value::as_array)
        .map(|urls| {
            urls.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// Switches the file of `url` off, or back on.
pub fn set_disabled(settings: &mut File, url: &str, off: bool) {
    let mut urls = disabled(settings);
    urls.retain(|held| held != url);
    if off {
        urls.push(url.to_owned());
    }
    settings.set(&DISABLED, Value::from(urls));
}

/// The entries of a list as it is held, with anything that is no entry
/// with a URL left out.
pub fn listed(list: Option<&Value>) -> Vec<Value> {
    list.and_then(Value::as_array)
        .map(|entries| {
            entries
                .iter()
                .filter(|entry| entry.get("url").and_then(Value::as_str).is_some())
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

/// The list `list` with `entry` at its end, in place of one with its URL.
pub fn added(list: Option<&Value>, entry: Value) -> Value {
    let url = entry.get("url").cloned();
    let mut entries = listed(list);
    entries.retain(|held| held.get("url") != url.as_ref());
    entries.push(entry);
    Value::from(entries)
}

/// The list `list` without the entry of `url`, and whether it held one.
pub fn removed(list: Option<&Value>, url: &str) -> (Value, bool) {
    let mut entries = listed(list);
    let before = entries.len();
    entries.retain(|held| held.get("url").and_then(Value::as_str) != Some(url));
    let found = entries.len() != before;
    (Value::from(entries), found)
}

/// One file of the Data Bank: an entry of `extension_settings.attachments`,
/// `extension_settings.character_attachments[avatar]` or the chat's
/// `chat_metadata.attachments`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BankFile {
    /// Where the file is stored, `/user/files/<name>`.
    pub url: String,
    pub name: String,
    /// Its length in bytes, as the entry records it.
    pub size: usize,
}

/// The files of the Data Bank a chat with the card `avatar` draws on: the
/// global ones, the character's and the chat's, without the ones
/// `extension_settings.disabled_attachments` switches off. A group chat, with
/// no `avatar`, draws on no character's files, as SillyTavern finds no
/// `this_chid` in a group.
pub fn data_bank(
    settings: &File,
    avatar: Option<&str>,
    metadata: Option<&Map<String, Value>>,
) -> Vec<BankFile> {
    let disabled = disabled(settings);
    let lists = [
        settings.at(&Shelf::Global.path()),
        avatar.and_then(|avatar| settings.at(&Shelf::Character(avatar).path())),
        metadata.and_then(|metadata| metadata.get(CHAT_KEY)),
    ];
    lists
        .into_iter()
        .flatten()
        .filter_map(Value::as_array)
        .flatten()
        .filter_map(|entry| {
            Some(BankFile {
                url: entry.get("url")?.as_str()?.to_owned(),
                name: entry
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                size: entry
                    .get("size")
                    .and_then(Value::as_u64)
                    .and_then(|size| usize::try_from(size).ok())
                    .unwrap_or_default(),
            })
        })
        .filter(|file| !disabled.contains(&file.url))
        .collect()
}
