use std::collections::{HashMap, HashSet};
use std::fs::{self, Metadata};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::Value;

use super::group::{Group, NewGroup};
use crate::format::chat::{Timestamp, thumbnail_url};
use crate::store::characters::{Character, humanized_time};
use crate::store::chats::{At, ChatError, Chats, Folder, Fork, Forked, Overwrite};
use crate::store::data_dir::{DataDir, DataDirError, Kind};

/// Why an operation on the groups turned out wrong.
#[derive(Debug, thiserror::Error)]
pub enum GroupError {
    #[error(transparent)]
    Data(#[from] DataDirError),
    #[error(transparent)]
    Chat(#[from] ChatError),
    #[error("there is no group {0:?}")]
    Missing(String),
    #[error("the group file {0:?} holds no group")]
    Unreadable(String),
    #[error("the group {group:?} has no chat {chat:?}")]
    NotInGroup { group: String, chat: String },
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
}

/// The `groups` folder of a data folder: one `<id>.json` per group, whose
/// chats lie in `group chats`. Every operation leaves both folders as
/// SillyTavern's `src/endpoints/groups.js` and the group functions of its
/// `public/scripts/group-chats.js` leave them
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/groups.js>).
///
/// The messages of a group chat are read and written through [`Chats`] with
/// [`Folder::Group`]; what changes the group's own list of chats takes the
/// [`Chats`] too.
#[derive(Clone, Debug)]
pub struct Groups {
    data: DataDir,
}

impl Groups {
    #[must_use]
    pub fn new(data: DataDir) -> Self {
        Self { data }
    }

    /// Every group, sorted by file name, as `/api/groups/all` answers: each
    /// with `date_added` and `create_date` from when its file was made, and
    /// `date_last_chat` and `chat_size` from the files of its chats. A file
    /// that holds no group is left out, as it is there.
    pub fn list(&self) -> Result<Vec<Group>, GroupError> {
        let chats = chat_files(&self.data.files(Kind::GroupChats, "jsonl")?);
        let mut found = Vec::new();
        for (path, mut group) in self.parsed()? {
            let Ok(stat) = fs::metadata(&path) else {
                continue;
            };
            let born = js_millis(stat.created().unwrap_or(UNIX_EPOCH));
            group.set("date_added", born.clone());
            group.set("create_date", iso_of(&born).into());
            let (last, size) = chat_stats(&group, &chats);
            group.set("date_last_chat", last);
            group.set("chat_size", size.into());
            found.push(group);
        }
        Ok(found)
    }

    /// Every group as its file holds it, sorted by file name, without what
    /// [`Self::list`] adds from the files of its chats.
    pub fn stored(&self) -> Result<Vec<Group>, GroupError> {
        Ok(self.parsed()?.into_iter().map(|(_, group)| group).collect())
    }

    fn parsed(&self) -> Result<Vec<(PathBuf, Group)>, GroupError> {
        let mut found = Vec::new();
        for path in self.data.files(Kind::Groups, "json")? {
            if let Some(group) = fs::read(&path)
                .ok()
                .and_then(|raw| Group::parse(&String::from_utf8_lossy(&raw)))
            {
                found.push((path, group));
            }
        }
        Ok(found)
    }

    /// The group `groups/<id>.json` holds, as it is stored.
    pub fn get(&self, id: &str) -> Result<Group, GroupError> {
        let path = self.path(id)?;
        let raw = fs::read(&path).map_err(|source| missing(&path, id, source))?;
        Group::parse(&String::from_utf8_lossy(&raw))
            .ok_or_else(|| GroupError::Unreadable(id.to_owned()))
    }

    /// Makes a group as `/api/groups/create` does, under the id
    /// `String(Date.now())` gives at `now`, and answers it. Where SillyTavern
    /// would write over a group made in the same millisecond, the id here
    /// moves on to the next free one.
    pub fn create(&self, new: NewGroup, now: Timestamp) -> Result<Group, GroupError> {
        let mut millis = now.unix_millis();
        while self.path(&millis.to_string())?.exists() {
            millis += 1;
        }
        let group = new.into_group(&millis.to_string());
        self.save(&group)?;
        Ok(group)
    }

    /// Writes `group` to `groups/<id>.json`, whole, as `/api/groups/edit`
    /// does: `JSON.stringify(group, null, 4)`.
    pub fn save(&self, group: &Group) -> Result<(), GroupError> {
        let path = self.path(group.id())?;
        self.data.write(&path, &mut group.render().as_bytes())?;
        Ok(())
    }

    /// Removes the group and every chat it names, as `/api/groups/delete`
    /// does. The chats go first, so that a run which stops halfway leaves a
    /// group whose delete can be run again.
    pub fn delete(&self, id: &str) -> Result<(), GroupError> {
        let path = self.path(id)?;
        if !path.is_file() {
            return Err(GroupError::Missing(id.to_owned()));
        }
        if let Ok(group) = self.get(id) {
            for chat in group.chats() {
                let file = self
                    .data
                    .file(Kind::GroupChats, &[&format!("{chat}.jsonl")])?;
                remove(&self.data, &file)?;
            }
        }
        remove(&self.data, &path)
    }

    /// Starts a chat in the group, as `createNewGroupChat` does: a chat named
    /// for `now` the way `humanizedDateTime` names it goes last in the group's
    /// chats and becomes the one the group is on. Its file is written by the
    /// first save, as in SillyTavern. Answers the chat's name.
    pub fn start_chat(&self, id: &str, now: Timestamp) -> Result<String, GroupError> {
        let mut group = self.get(id)?;
        let name = self.fresh_chat(now, &group.chats())?;
        let mut chats = owned(&group.chats());
        chats.push(name.clone());
        group.set_chats(chats, name.clone());
        self.save(&group)?;
        Ok(name)
    }

    /// Puts the group on its chat `chat`, as `openGroupChat` does, and marks
    /// `now` as the group's last chat.
    pub fn open_chat(&self, id: &str, chat: &str, now: Timestamp) -> Result<(), GroupError> {
        let mut group = self.get(id)?;
        let chats = member_chats(&group, chat)?;
        group.set_chats(chats, chat.to_owned());
        group.set("date_last_chat", now.unix_millis().into());
        self.save(&group)
    }

    /// Renames the group's chat `from` to `to`, as `renameGroupChat` does: the
    /// file is renamed, the new name goes last in the group's chats, and the
    /// group follows it when it was on that chat. Answers the name the file
    /// ended up with.
    pub fn rename_chat(
        &self,
        chats: &Chats,
        id: &str,
        from: &str,
        to: &str,
    ) -> Result<String, GroupError> {
        let mut group = self.get(id)?;
        let mut names = member_chats(&group, from)?;
        let renamed = chats.rename(Folder::Group, from, to)?;
        names.retain(|name| name != from);
        names.push(renamed.clone());
        let current = if group.chat_id() == from {
            renamed.clone()
        } else {
            group.chat_id().to_owned()
        };
        group.set_chats(names, current);
        self.save(&group)?;
        Ok(renamed)
    }

    /// Deletes the group's chat `chat`, as `deleteGroupChatByName` does: the
    /// file goes, the chat leaves the group's list, and a group that was on it
    /// moves to its last chat, or to a new one named for `now` when none is
    /// left. A chat the group names but never saved leaves the list all the
    /// same.
    pub fn delete_chat(
        &self,
        chats: &Chats,
        id: &str,
        chat: &str,
        now: Timestamp,
    ) -> Result<(), GroupError> {
        let mut group = self.get(id)?;
        let mut names = member_chats(&group, chat)?;
        match chats.delete(Folder::Group, chat) {
            Ok(()) | Err(ChatError::Missing(_)) => (),
            Err(error) => return Err(error.into()),
        }
        names.retain(|name| name != chat);
        let current = if group.chat_id() == chat {
            names
                .last()
                .cloned()
                .unwrap_or_else(|| humanized_time(system_time(now)))
        } else {
            group.chat_id().to_owned()
        };
        group.set_chats(names, current);
        self.save(&group)
    }

    /// Forks the group's chat at `at`, as [`Chats::fork`] does,
    /// and puts the copy last in the group's chats, as
    /// `saveGroupBookmarkChat` does
    /// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/group-chats.js#L2359>).
    /// The group stays on the chat it is on.
    pub fn fork_chat(
        &self,
        chats: &Chats,
        id: &str,
        at: At<'_>,
        fork: Fork<'_>,
        now: Timestamp,
    ) -> Result<Forked, GroupError> {
        let mut group = self.get(id)?;
        let mut names = member_chats(&group, at.chat)?;
        let forked = chats.fork(Folder::Group, at, fork, now)?;
        names.push(forked.name.clone());
        let current = group.chat_id().to_owned();
        group.set_chats(names, current);
        self.save(&group)?;
        Ok(forked)
    }

    /// Imports `text` into the group as a new chat named for `now`, as
    /// `importGroupChat` does: the file is copied as it is and goes last in
    /// the group's chats. Answers the chat's name.
    pub fn import_chat(
        &self,
        chats: &Chats,
        id: &str,
        text: &str,
        now: Timestamp,
    ) -> Result<String, GroupError> {
        let mut group = self.get(id)?;
        let name = chats.import_group(text, now)?;
        let mut names = owned(&group.chats());
        names.push(name.clone());
        let current = group.chat_id().to_owned();
        group.set_chats(names, current);
        self.save(&group)?;
        Ok(name)
    }

    /// Turns the character's chat `chat` into a group chat, as
    /// `convertSoloToGroupChat` does
    /// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/bookmarks.js#L331>):
    /// a new group `Group: <name>`, numbered when that name is taken, holds
    /// the character alone and a copy of the chat named for `now`. The
    /// character's own chat stays as it is. Answers the new group.
    pub fn convert(
        &self,
        chats: &Chats,
        character: &Character,
        chat: &str,
        now: Timestamp,
    ) -> Result<Group, GroupError> {
        let solo = chats.read(Folder::Card(&character.stem), chat)?;
        let avatar = format!("{}.png", character.stem);
        let chat_name = self.fresh_chat(now, &[])?;
        let new = NewGroup {
            name: Some(self.free_name(&format!("Group: {}", character.card.name))?),
            members: vec![avatar.clone()],
            avatar_url: Some(thumbnail_url(&avatar)),
            fav: Some(character.card.extensions.fav),
            chat_id: Some(chat_name.clone()),
            chats: Some(vec![chat_name.clone()]),
            ..NewGroup::default()
        };
        let group = self.create(new, now)?;
        let converted = solo.to_group(character.card.chat_name(), &avatar, now.unix_millis());
        chats.save(
            Folder::Group,
            &chat_name,
            &converted,
            Overwrite::Forced,
            now,
        )?;
        Ok(group)
    }

    /// The chat name `humanizedDateTime` gives at `now`, moved on a
    /// millisecond at a time past any name `taken` holds or a file of
    /// `group chats` already has, so that two chats started in one
    /// millisecond do not share a file.
    fn fresh_chat(&self, now: Timestamp, taken: &[&str]) -> Result<String, GroupError> {
        let mut millis = now.unix_millis();
        loop {
            let name = humanized_time(system_time(Timestamp::from_unix_millis(millis)));
            let file = self
                .data
                .file(Kind::GroupChats, &[&format!("{name}.jsonl")])?;
            if !taken.contains(&name.as_str()) && !file.exists() {
                return Ok(name);
            }
            millis += 1;
        }
    }

    /// `getUniqueName`: `base`, then `base (1)`, `base (2)` and so on, until no
    /// group carries the name.
    fn free_name(&self, base: &str) -> Result<String, GroupError> {
        let taken: Vec<String> = self
            .list()?
            .iter()
            .map(|group| group.name().to_owned())
            .collect();
        let mut name = base.to_owned();
        let mut turn = 1u32;
        while taken.contains(&name) {
            name = format!("{base} ({turn})");
            turn += 1;
        }
        Ok(name)
    }

    fn path(&self, id: &str) -> Result<PathBuf, GroupError> {
        Ok(self.data.file(Kind::Groups, &[&format!("{id}.json")])?)
    }
}

/// The group's chats, once it is known to hold `chat`.
fn member_chats(group: &Group, chat: &str) -> Result<Vec<String>, GroupError> {
    let names = group.chats();
    if !names.contains(&chat) {
        return Err(GroupError::NotInGroup {
            group: group.id().to_owned(),
            chat: chat.to_owned(),
        });
    }
    Ok(owned(&names))
}

fn owned(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// The latest change among the group's chat files and their total length, as
/// `/api/groups/all` adds them up.
/// The length and last change of each group chat file, by file stem.
type ChatFiles = HashMap<String, Vec<(u64, SystemTime)>>;

fn chat_files(files: &[PathBuf]) -> ChatFiles {
    let mut found = ChatFiles::new();
    for path in files {
        let Ok(stat) = fs::metadata(path) else {
            continue;
        };
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        found
            .entry(stem.into_owned())
            .or_default()
            .push((stat.len(), modified(&stat)));
    }
    found
}

fn chat_stats(group: &Group, files: &ChatFiles) -> (Value, u64) {
    let names: HashSet<&str> = group.chats().into_iter().collect();
    let mut last = Value::from(0);
    let mut latest = 0.0;
    let mut size = 0;
    for (len, when) in names
        .into_iter()
        .filter_map(|name| files.get(name))
        .flatten()
    {
        size += len;
        let changed = js_millis(*when);
        if changed.as_f64().unwrap_or_default() > latest {
            latest = changed.as_f64().unwrap_or_default();
            last = changed;
        }
    }
    (last, size)
}

fn modified(stat: &Metadata) -> SystemTime {
    stat.modified().unwrap_or(UNIX_EPOCH)
}

/// A moment as Node's `Stats` gives it in `birthtimeMs` and `mtimeMs`:
/// milliseconds with the rest of the nanoseconds as a fraction, and a whole
/// number written without one.
fn js_millis(when: SystemTime) -> Value {
    let since = when.duration_since(UNIX_EPOCH).unwrap_or_default();
    let whole = i64::try_from(since.as_millis()).unwrap_or(i64::MAX);
    if since.subsec_nanos().is_multiple_of(1_000_000) {
        return whole.into();
    }
    let millis = since.as_secs() as f64 * 1e3 + f64::from(since.subsec_nanos()) / 1e6;
    millis.into()
}

/// `new Date(millis).toISOString()`.
fn iso_of(millis: &Value) -> String {
    let whole = millis
        .as_i64()
        .or_else(|| millis.as_f64().map(|float| float.floor() as i64))
        .unwrap_or_default();
    Timestamp::from_unix_millis(whole).to_iso()
}

fn system_time(when: Timestamp) -> SystemTime {
    UNIX_EPOCH + Duration::from_millis(u64::try_from(when.unix_millis()).unwrap_or_default())
}

fn remove(data: &DataDir, path: &Path) -> Result<(), GroupError> {
    match data.remove_file(path) {
        Err(error) if !error.is_not_found() => Err(error.into()),
        _ => Ok(()),
    }
}

fn missing(path: &Path, id: &str, source: io::Error) -> GroupError {
    match source.kind() {
        io::ErrorKind::NotFound => GroupError::Missing(id.to_owned()),
        _ => GroupError::Io {
            path: path.to_path_buf(),
            source,
        },
    }
}
