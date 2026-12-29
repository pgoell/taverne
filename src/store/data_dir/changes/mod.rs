pub(super) mod watch;

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};

use serde::Serialize;
use tokio::sync::{broadcast, watch as signal};
use utoipa::ToSchema;

use self::watch::Target;
use crate::store::data_dir::DataDir;

/// How many numbered changes are kept for a reader that reconnects, so that
/// it is sent what it missed rather than told to read everything again.
const KEPT: usize = 512;

/// How many changes a slow reader may fall behind before it is told to read
/// everything again.
const QUEUED: usize = 1024;

/// Something in the data folder changed, by taverne or by any other writer,
/// SillyTavern and hand edits included; or a reply is arriving.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Change {
    /// A chat was written, made or deleted.
    Chat {
        /// The card's file name without `.png`, or none for a group chat.
        card: Option<String>,
        /// The chat's file name without `.jsonl`.
        chat: String,
        /// The chat's revision now, or none once it is gone.
        revision: Option<String>,
    },
    /// A card, or the folder of its chats, was written, made, renamed or
    /// deleted.
    Character {
        /// The card's file name without `.png`.
        card: String,
    },
    /// A group was written, made or deleted.
    Group {
        /// The group's id.
        group: String,
    },
    /// A lorebook was written, made or deleted.
    World {
        /// The lorebook's name.
        world: String,
    },
    /// A chat completion preset was written, made or deleted.
    Preset {
        /// The preset's name.
        preset: String,
    },
    /// A quick reply set was written, made or deleted.
    QuickReplySet {
        /// The set's name.
        set: String,
    },
    /// A persona's picture was written, made or deleted.
    Persona,
    /// A background was written, made or deleted.
    Background,
    /// The settings or the keys changed.
    Settings,
    /// A reply to a chat is arriving: all of it that arrived so far. These
    /// come at most a few times a second, and are never sent again to a
    /// reader that reconnects.
    Replying {
        /// The card's file name without `.png`, or none for a group chat.
        card: Option<String>,
        /// The chat's file name without `.jsonl`.
        chat: String,
        /// The name of the character who replies.
        speaker: String,
        text: String,
        reasoning: String,
    },
    /// The reply to a chat ended. When it went into the chat, a `chat`
    /// change comes too, before this one or after it.
    Replied {
        /// The card's file name without `.png`, or none for a group chat.
        card: Option<String>,
        /// The chat's file name without `.jsonl`.
        chat: String,
    },
    /// The conversation with the assistant was saved.
    Assistant,
    /// Changes were missed, so whatever the reader holds may be stale: read
    /// it all again.
    Resync,
}

impl Change {
    fn numbered(&self) -> bool {
        !matches!(self, Self::Replying { .. } | Self::Resync)
    }
}

/// A change and the number it is sent under, which a reader that reconnects
/// names to be sent the changes after it. A reply arriving has none.
#[derive(Clone, Debug)]
pub struct Note {
    pub id: Option<u64>,
    pub change: Change,
}

/// The changes of one data folder, sent to every reader. The folder is
/// watched from the first [`Changes::subscribe`] on, so a server nobody reads
/// changes from watches nothing.
#[derive(Clone, Debug)]
pub struct Changes {
    inner: Arc<Inner>,
}

#[derive(Debug)]
struct Inner {
    data: DataDir,
    watch: bool,
    subscribed: AtomicBool,
    kept: Mutex<Kept>,
    sender: broadcast::Sender<Note>,
    watching: OnceLock<Option<watch::Watching>>,
    closed: signal::Sender<bool>,
}

/// Shared state attached to a [`DataDir`] for sole-writer mode: card/chat
/// mutation counters for [`crate::store::index::Index`] invalidation and direct
/// change listeners for [`Changes`] when filesystem watching is disabled.
#[derive(Debug, Default)]
pub(crate) struct Tracker {
    sole_writer: AtomicBool,
    has_listeners: AtomicBool,
    cards: AtomicU64,
    chats: AtomicU64,
    listeners: Mutex<Vec<Weak<Inner>>>,
}

impl Tracker {
    pub(crate) fn set_sole_writer(&self) {
        self.sole_writer.store(true, Ordering::Release);
    }

    pub(crate) fn is_sole_writer(&self) -> bool {
        self.sole_writer.load(Ordering::Acquire)
    }

    pub(crate) fn cards(&self) -> u64 {
        self.cards.load(Ordering::Acquire)
    }

    pub(crate) fn chats(&self) -> u64 {
        self.chats.load(Ordering::Acquire)
    }

    pub(crate) fn observing(&self) -> bool {
        if !self.has_listeners.load(Ordering::Acquire) {
            return false;
        }
        !self.active_listeners().is_empty()
    }

    pub(crate) fn record(&self, target: Target<'_>, revision: impl FnOnce() -> Option<String>) {
        self.bump(&target);
        let active = self.active_listeners();
        if active.is_empty() {
            return;
        }
        let change = target.into_change(revision);
        for inner in active {
            inner.publish(change.clone());
        }
    }

    pub(crate) fn record_rename(
        &self,
        from: Option<Target<'_>>,
        to: Option<Target<'_>>,
        to_revision: impl FnOnce() -> Option<String>,
    ) {
        if let Some(target) = &from {
            self.bump(target);
        }
        if let Some(target) = &to {
            self.bump(target);
        }
        let active = self.active_listeners();
        if active.is_empty() {
            return;
        }
        let first = from.map(|target| target.into_change(|| None));
        let second = to.map(|target| target.into_change(to_revision));
        if let Some(change) = &first {
            for inner in &active {
                inner.publish(change.clone());
            }
        }
        if let Some(change) = second
            && first.as_ref() != Some(&change)
        {
            for inner in &active {
                inner.publish(change.clone());
            }
        }
    }

    fn bump(&self, target: &Target<'_>) {
        if target.dirties_cards() {
            self.cards.fetch_add(1, Ordering::Release);
        }
        if target.dirties_chats() {
            self.chats.fetch_add(1, Ordering::Release);
        }
    }

    fn register(&self, inner: &Arc<Inner>) {
        let mut listeners = self
            .listeners
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        listeners.retain(|weak| weak.strong_count() > 0);
        listeners.push(Arc::downgrade(inner));
        self.has_listeners.store(true, Ordering::Release);
    }

    fn active_listeners(&self) -> Vec<Arc<Inner>> {
        if !self.has_listeners.load(Ordering::Acquire) {
            return Vec::new();
        }
        let mut listeners = self
            .listeners
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut live = Vec::new();
        listeners.retain(|weak| match weak.upgrade() {
            Some(inner) => {
                if inner.subscribed.load(Ordering::Acquire) {
                    live.push(inner);
                }
                true
            }
            None => false,
        });
        if listeners.is_empty() {
            self.has_listeners.store(false, Ordering::Release);
        }
        live
    }
}

#[derive(Debug)]
struct Kept {
    next: u64,
    notes: VecDeque<Note>,
}

impl Changes {
    #[must_use]
    pub fn new(data: DataDir) -> Self {
        let watch = !data.is_sole_writer();
        Self::build(data, watch)
    }

    /// A feed that receives mutations made through `data` directly without
    /// spawning a filesystem watcher thread or consuming inotify watches.
    #[must_use]
    pub fn without_watch(data: DataDir) -> Self {
        Self::build(data, false)
    }

    fn build(data: DataDir, watch: bool) -> Self {
        let (sender, _) = broadcast::channel(QUEUED);
        let started = u64::try_from(jiff::Timestamp::now().as_microsecond()).unwrap_or_default();
        let inner = Arc::new(Inner {
            data: data.clone(),
            watch,
            subscribed: AtomicBool::new(false),
            kept: Mutex::new(Kept {
                next: started,
                notes: VecDeque::new(),
            }),
            sender,
            watching: OnceLock::new(),
            closed: signal::Sender::new(false),
        });
        if !watch {
            data.tracker().register(&inner);
        }
        Self { inner }
    }

    /// Whether a filesystem watcher is currently active for this feed.
    #[must_use]
    pub fn is_watching(&self) -> bool {
        self.inner.watching.get().is_some_and(Option::is_some)
    }

    /// Whether anyone reads the changes, so a writer can spare building one
    /// nobody is sent.
    #[must_use]
    pub fn read(&self) -> bool {
        self.inner.sender.receiver_count() > 0
    }

    /// Ends every feed, now and from now on, so that a server shutting down
    /// is not held open by its readers.
    pub fn close(&self) {
        self.inner.closed.send_replace(true);
    }

    /// Sends `change` to every reader.
    pub fn announce(&self, change: Change) {
        self.inner.publish(change);
    }

    /// The changes from now on, after the ones made since `after`, the
    /// number of the last change the reader was sent. When those are no
    /// longer kept, or `after` is no number this server gave, the feed
    /// starts with [`Change::Resync`].
    #[must_use]
    pub fn subscribe(&self, after: Option<u64>) -> Feed {
        self.inner.subscribed.store(true, Ordering::Release);
        if self.inner.watch {
            self.inner
                .watching
                .get_or_init(|| watch::start(&self.inner.data, Arc::downgrade(&self.inner)));
        }
        let kept = self
            .inner
            .kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let live = self.inner.sender.subscribe();
        let replay = match after {
            None => VecDeque::new(),
            Some(after) => {
                let first = kept
                    .notes
                    .front()
                    .and_then(|note| note.id)
                    .unwrap_or(kept.next);
                if after >= kept.next || after.saturating_add(1) < first {
                    VecDeque::from([resync()])
                } else {
                    kept.notes
                        .iter()
                        .filter(|note| note.id.is_some_and(|id| id > after))
                        .cloned()
                        .collect()
                }
            }
        };
        Feed {
            replay,
            live,
            closed: self.inner.closed.subscribe(),
            _changes: self.clone(),
        }
    }
}

impl Inner {
    fn publish(&self, change: Change) {
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        let id = change.numbered().then(|| {
            let id = kept.next;
            kept.next += 1;
            id
        });
        let note = Note { id, change };
        if id.is_some() {
            if kept.notes.len() == KEPT {
                kept.notes.pop_front();
            }
            kept.notes.push_back(note.clone());
        }
        let _unread = self.sender.send(note);
    }
}

fn resync() -> Note {
    Note {
        id: None,
        change: Change::Resync,
    }
}

/// One reader's changes.
#[derive(Debug)]
pub struct Feed {
    replay: VecDeque<Note>,
    live: broadcast::Receiver<Note>,
    closed: signal::Receiver<bool>,
    _changes: Changes,
}

impl Feed {
    /// The next change, waiting for one, or none once the changes are
    /// closed. A reader that fell too far behind is sent [`Change::Resync`]
    /// in place of what it missed.
    pub async fn next(&mut self) -> Option<Note> {
        if *self.closed.borrow() {
            return None;
        }
        if let Some(note) = self.replay.pop_front() {
            return Some(note);
        }
        tokio::select! {
            received = self.live.recv() => Some(match received {
                Ok(note) => note,
                Err(broadcast::error::RecvError::Lagged(_)) => resync(),
                Err(broadcast::error::RecvError::Closed) => {
                    unreachable!("the feed holds the sender")
                }
            }),
            _ = self.closed.wait_for(|closed| *closed) => None,
        }
    }
}
