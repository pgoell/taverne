use std::collections::BTreeSet;
use std::fmt;
use std::path::{Component, Path, PathBuf};
use std::sync::Weak;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};
use std::{fs, io, thread};

use notify::{Config, EventKind, PollWatcher, RecommendedWatcher, RecursiveMode, Watcher};
use tracing::warn;

use super::{Change, Inner};
use crate::store::chats::Revision;
use crate::store::data_dir::{DataDir, Kind};

/// How long a burst of file events is gathered before it is sent, so that a
/// file written as a temp file and renamed is announced once.
const GATHERED: Duration = Duration::from_millis(120);

/// How often the folder is scanned when the system cannot report changes,
/// as a network share or a full inotify watch table cannot.
const SCANNED: Duration = Duration::from_secs(2);

/// The watch on a data folder, which stops when it is dropped.
pub(super) struct Watching {
    _watcher: Box<dyn Watcher + Send + Sync>,
}

impl fmt::Debug for Watching {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Watching")
    }
}

/// Watches the user folder of `data` and announces each change on `inner`
/// until `inner` is gone. Answers none, and logs why, when the folder can be
/// watched neither by the system's events nor by scanning it.
pub(super) fn start(data: &DataDir, inner: Weak<Inner>) -> Option<Watching> {
    watching(data, inner)
        .inspect_err(|failed| warn!(%failed, "the data folder cannot be watched"))
        .ok()
}

fn watching(data: &DataDir, inner: Weak<Inner>) -> io::Result<Watching> {
    let user = data.user().to_path_buf();
    fs::create_dir_all(&user)?;
    let (events, received) = mpsc::channel();
    let watcher = watcher(&user, events).map_err(io::Error::other)?;
    let data = data.clone();
    thread::Builder::new()
        .name("taverne-watch".to_owned())
        .spawn(move || gather(&data, &received, &inner))?;
    Ok(Watching { _watcher: watcher })
}

type Events = mpsc::Sender<notify::Result<notify::Event>>;

fn watcher(user: &Path, events: Events) -> notify::Result<Box<dyn Watcher + Send + Sync>> {
    let native = RecommendedWatcher::new(events.clone(), Config::default()).and_then(|mut w| {
        w.watch(user, RecursiveMode::Recursive)?;
        Ok(Box::new(w) as Box<dyn Watcher + Send + Sync>)
    });
    let failed = match native {
        Ok(watcher) => return Ok(watcher),
        Err(failed) => failed,
    };
    warn!(%failed, "the system cannot report changes to the data folder; scanning it instead");
    let config = Config::default().with_poll_interval(SCANNED);
    PollWatcher::new(events, config).and_then(|mut w| {
        w.watch(user, RecursiveMode::Recursive)?;
        Ok(Box::new(w) as Box<dyn Watcher + Send + Sync>)
    })
}

fn gather(data: &DataDir, received: &Receiver<notify::Result<notify::Event>>, inner: &Weak<Inner>) {
    while let Ok(first) = received.recv() {
        let mut paths = BTreeSet::new();
        take(first, &mut paths);
        let until = Instant::now() + GATHERED;
        while let Some(left) = until.checked_duration_since(Instant::now()) {
            match received.recv_timeout(left) {
                Ok(event) => take(event, &mut paths),
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        let Some(inner) = inner.upgrade() else {
            return;
        };
        let changes: BTreeSet<_> = paths
            .iter()
            .filter_map(|path| {
                classify(data.user(), path).map(|target| target.into_change(|| revision(path)))
            })
            .collect();
        for change in changes {
            inner.publish(change);
        }
    }
}

/// What a folder made in one go holds, `depth` folders down, which the
/// system reports no events for when it was written before the folder was
/// watched.
pub(crate) fn inside(path: &Path, depth: usize) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(path) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if depth > 1 && entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            found.extend(inside(&path, depth - 1));
        }
        found.push(path);
    }
    found
}

fn take(event: notify::Result<notify::Event>, paths: &mut BTreeSet<PathBuf>) {
    match event {
        Ok(event) => match event.kind {
            EventKind::Create(_) => {
                for path in event.paths {
                    paths.extend(inside(&path, 2));
                    paths.insert(path);
                }
            }
            EventKind::Modify(_) | EventKind::Remove(_) | EventKind::Any => {
                paths.extend(event.paths);
            }
            EventKind::Access(_) | EventKind::Other => {}
        },
        Err(failed) => warn!(%failed, "watching the data folder failed"),
    }
}

/// Which tracked item in the user folder a path belongs to.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Target<'a> {
    Settings,
    CardChats(&'a str),
    Chat { card: Option<&'a str>, chat: String },
    Sprite(&'a str),
    Character(String),
    Group(String),
    World(String),
    Preset(String),
    QuickReplySet(String),
    Persona,
    Background,
}

impl Target<'_> {
    pub(crate) fn is_chat(&self) -> bool {
        matches!(self, Self::Chat { .. })
    }

    pub(crate) fn dirties_cards(&self) -> bool {
        matches!(self, Self::Character(_))
    }

    pub(crate) fn dirties_chats(&self) -> bool {
        matches!(self, Self::Chat { .. } | Self::CardChats(_))
    }

    pub(crate) fn into_change(self, revision: impl FnOnce() -> Option<String>) -> Change {
        match self {
            Self::Settings => Change::Settings,
            Self::CardChats(card) | Self::Sprite(card) => Change::Character {
                card: card.to_owned(),
            },
            Self::Chat { card, chat } => Change::Chat {
                card: card.map(str::to_owned),
                chat,
                revision: revision(),
            },
            Self::Character(card) => Change::Character { card },
            Self::Group(group) => Change::Group { group },
            Self::World(world) => Change::World { world },
            Self::Preset(preset) => Change::Preset { preset },
            Self::QuickReplySet(set) => Change::QuickReplySet { set },
            Self::Persona => Change::Persona,
            Self::Background => Change::Background,
        }
    }
}

/// What a change to the file at `path` affects, or none for a file nobody
/// tracks: thumbnails, backups, temp files and the like.
pub(crate) fn classify<'a>(user: &Path, path: &'a Path) -> Option<Target<'a>> {
    let names: Vec<&'a str> = path
        .strip_prefix(user)
        .ok()?
        .components()
        .map(|part| match part {
            Component::Normal(name) => name.to_str(),
            _ => None,
        })
        .collect::<Option<_>>()?;
    if names.iter().any(|name| name.starts_with('.')) {
        return None;
    }
    match names.as_slice() {
        ["settings.json" | "secrets.json"] => Some(Target::Settings),
        [folder, card] if *folder == Kind::Chats.folder() => Some(Target::CardChats(card)),
        [folder, card, file] if *folder == Kind::Chats.folder() => Some(Target::Chat {
            card: Some(card),
            chat: stem(file, ".jsonl")?,
        }),
        [folder, card, _sprite] if *folder == Kind::Characters.folder() => {
            Some(Target::Sprite(card))
        }
        [folder, file] => in_folder(folder, file),
        _ => None,
    }
}

fn in_folder<'a>(folder: &str, file: &str) -> Option<Target<'a>> {
    let kind = Kind::ALL.into_iter().find(|kind| kind.folder() == folder)?;
    match kind {
        Kind::GroupChats => Some(Target::Chat {
            card: None,
            chat: stem(file, ".jsonl")?,
        }),
        Kind::Characters => stem(file, ".png").map(Target::Character),
        Kind::Groups => stem(file, ".json").map(Target::Group),
        Kind::Worlds => stem(file, ".json").map(Target::World),
        Kind::OpenAiSettings => stem(file, ".json").map(Target::Preset),
        Kind::QuickReplies => stem(file, ".json").map(Target::QuickReplySet),
        Kind::UserAvatars => Some(Target::Persona),
        Kind::Backgrounds => Some(Target::Background),
        _ => None,
    }
}

fn stem(name: &str, extension: &str) -> Option<String> {
    let cut = name.len().checked_sub(extension.len())?;
    name.get(cut..)?
        .eq_ignore_ascii_case(extension)
        .then(|| name[..cut].to_owned())
}

pub(crate) fn revision(path: &Path) -> Option<String> {
    match fs::read(path) {
        Ok(bytes) => Some(Revision::of(&bytes).to_string()),
        Err(failed) if failed.kind() == io::ErrorKind::NotFound => None,
        Err(failed) => {
            warn!(file = %path.display(), %failed, "a changed chat cannot be read");
            None
        }
    }
}
