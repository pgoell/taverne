/// Exporting and importing the SillyTavern user folder as a portable `.zip`
/// archive.
pub mod archive;
/// The pictures, videos, sounds and files messages carry.
pub mod attachments;
/// What changes in the data folder, by any writer, sent to every reader as
/// it happens.
pub mod changes;
/// Reading every file of a data folder, to see what the code makes of a real
/// SillyTavern folder.
pub mod check;
mod layout;
mod quota;

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use sha2::{Digest, Sha256};

use self::changes::Tracker;
use self::changes::watch::{self, Target};
pub use self::layout::Kind;
pub(crate) use self::layout::safe_name;
use crate::store::chats::Revision;
use crate::store::settings::secrets::{self, SecretsCipher};
use quota::{DiskQuota, Reservation};

const DATA_ENV: &str = "TAVERNE_DATA";
const DEFAULT_ROOT: &str = "data";
const USER: &str = "default-user";

/// Why the data folder turned a request down.
#[derive(Debug, thiserror::Error)]
pub enum DataDirError {
    #[error("no data folder at {}: set {DATA_ENV} to SillyTavern's data folder", .0.display())]
    Missing(PathBuf),
    #[error("the data folder {} is not a folder", .0.display())]
    NotAFolder(PathBuf),
    #[error("{0:?} is no file name")]
    Name(String),
    #[error("{} is outside the data folder", .0.display())]
    Outside(PathBuf),
    #[error("workspace disk quota of {limit} bytes exceeded")]
    QuotaExceeded { limit: u64 },
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
}

impl DataDirError {
    /// Whether this error is a missing file or folder.
    #[must_use]
    pub fn is_not_found(&self) -> bool {
        matches!(self, Self::Io { source, .. } if source.kind() == io::ErrorKind::NotFound)
    }
}

/// SillyTavern's data folder, as one user's: a root that holds `default-user`,
/// which holds the folders [`Kind`] names. Every path taverne reads or writes
/// comes from here, so a name from outside cannot name a file elsewhere.
#[derive(Clone, Debug)]
pub struct DataDir {
    user: PathBuf,
    secrets_cipher: Option<SecretsCipher>,
    tracker: Arc<Tracker>,
    disk_quota: Option<Arc<DiskQuota>>,
    max_vectors: Option<usize>,
}

impl DataDir {
    /// Opens the data folder under `root`, the folder SillyTavern's `dataRoot`
    /// points at. Fails when `root` is missing or is not a folder. The
    /// `default-user` folder and the folders under it are made when something
    /// is written to them, as SillyTavern makes them at start.
    pub fn open(root: &Path) -> Result<Self, DataDirError> {
        let found = fs::metadata(root).map_err(|source| match source.kind() {
            io::ErrorKind::NotFound => DataDirError::Missing(root.to_path_buf()),
            _ => DataDirError::Io {
                path: root.to_path_buf(),
                source,
            },
        })?;
        if !found.is_dir() {
            return Err(DataDirError::NotAFolder(root.to_path_buf()));
        }
        Ok(Self {
            user: root.join(USER),
            secrets_cipher: None,
            tracker: Arc::default(),
            disk_quota: None,
            max_vectors: None,
        })
    }

    /// Returns the same data folder configured to encrypt `secrets.json` at
    /// rest with `cipher`.
    #[must_use]
    pub fn with_secrets_cipher(mut self, cipher: SecretsCipher) -> Self {
        self.secrets_cipher = Some(cipher);
        self
    }

    /// Returns the same data folder capped at `max_bytes` across
    /// `default-user` and `_taverne`.
    #[must_use]
    pub fn with_max_disk_bytes(mut self, max_bytes: u64) -> Self {
        self.disk_quota = Some(Arc::new(DiskQuota::new(max_bytes)));
        self
    }

    /// Returns the same data folder with vector storage capped at `max` items.
    #[must_use]
    pub fn with_max_vectors(mut self, max: usize) -> Self {
        self.max_vectors = Some(max);
        self
    }

    /// The maximum number of vector items allowed, or `None` when unlimited.
    pub fn max_vectors(&self) -> Option<usize> {
        self.max_vectors
    }

    /// The cipher configured for `secrets.json`, or `None` in plaintext mode.
    pub fn secrets_cipher(&self) -> Option<&SecretsCipher> {
        self.secrets_cipher.as_ref()
    }

    /// Marks this data folder as sole-writer mode: mutations through it
    /// announce changes directly without a filesystem watcher, and
    /// [`crate::store::index::Index`] skips directory scans while no card or
    /// chat has been mutated.
    #[must_use]
    pub fn without_watch(self) -> Self {
        self.tracker.set_sole_writer();
        self
    }

    /// Whether this data folder runs in sole-writer mode without filesystem
    /// watching.
    #[must_use]
    pub fn is_sole_writer(&self) -> bool {
        self.tracker.is_sole_writer()
    }

    pub(crate) fn set_sole_writer(&self) {
        self.tracker.set_sole_writer();
    }

    pub(crate) fn tracker(&self) -> &Tracker {
        &self.tracker
    }

    pub(crate) fn cards_generation(&self) -> u64 {
        self.tracker.cards()
    }

    pub(crate) fn chats_generation(&self) -> u64 {
        self.tracker.chats()
    }

    /// Opens the folder `TAVERNE_DATA` names, or `data` in the working
    /// directory when it is unset or empty.
    pub fn from_env() -> Result<Self, DataDirError> {
        let set = std::env::var_os(DATA_ENV).filter(|value| !value.is_empty());
        Self::open(set.as_deref().map_or(Path::new(DEFAULT_ROOT), Path::new))
    }

    /// The user folder, `<root>/default-user`.
    pub fn user(&self) -> &Path {
        &self.user
    }

    /// The folder `kind` names.
    pub fn path(&self, kind: Kind) -> PathBuf {
        self.user.join(kind.folder())
    }

    /// `names` joined under `kind`'s folder, each turned into the file name
    /// SillyTavern's `sanitize-filename` would give it: the characters
    /// `/ ? < > \ : * | "` and the control characters go, as do trailing dots
    /// and spaces. A name over 255 bytes is cut to that, with its extension
    /// kept and a short digest of the whole name before it. Fails when a name is left
    /// with nothing, which is what a name of dots only, an empty name and a
    /// Windows device name such as `con` come to.
    pub fn file(&self, kind: Kind, names: &[&str]) -> Result<PathBuf, DataDirError> {
        let mut path = self.path(kind);
        for name in names {
            let safe = safe_name(name).ok_or_else(|| DataDirError::Name((*name).to_owned()))?;
            path.push(safe);
        }
        Ok(path)
    }

    /// The `settings.json` of the user folder.
    pub fn settings(&self) -> PathBuf {
        self.user.join("settings.json")
    }

    /// The `secrets.json` of the user folder.
    pub fn secrets(&self) -> PathBuf {
        self.user.join("secrets.json")
    }

    /// The `stats.json` of the user folder, where SillyTavern keeps how much
    /// each character was chatted with.
    pub fn stats(&self) -> PathBuf {
        self.user.join("stats.json")
    }

    /// Where taverne keeps its index over the cards and chats:
    /// `<root>/_taverne/index.sqlite`, beside `default-user` rather than in it,
    /// so that SillyTavern never sees it.
    pub fn index(&self) -> PathBuf {
        self.user.with_file_name("_taverne").join("index.sqlite")
    }

    /// Where taverne keeps the embeddings of its vector storage:
    /// `<root>/_taverne/vectors.sqlite`, beside the index. Everything in it is
    /// worked out again from the chats, the files and the lorebooks, so it
    /// may be deleted at any time.
    pub fn vectors(&self) -> PathBuf {
        self.user.with_file_name("_taverne").join("vectors.sqlite")
    }

    /// Where taverne keeps durable Discover recommender state (swipe events and
    /// AI tag cache): `<root>/_taverne/discover.sqlite`, beside the index.
    pub fn discover(&self) -> PathBuf {
        self.user.with_file_name("_taverne").join("discover.sqlite")
    }

    /// Writes everything `source` reads to `path`, which [`Self::file`],
    /// [`Self::settings`] or [`Self::secrets`] named, making the folders above
    /// it. Fills a temp file beside `path` and renames it over `path`, so a
    /// reader finds either the file as it was or the whole new one, and a write
    /// that stops halfway leaves the old file and no temp file behind. Fails
    /// when `path` is not under the user folder, or holds a `.` or `..`.
    pub fn write(&self, path: &Path, source: &mut dyn Read) -> Result<(), DataDirError> {
        self.write_with_mode(path, source, false, Durability::Full)
    }

    /// Like [`Self::write`], with owner-only permissions (`0o600` on Unix) so
    /// files carrying credentials are never group- or world-readable.
    pub fn write_private(&self, path: &Path, source: &mut dyn Read) -> Result<(), DataDirError> {
        self.write_with_mode(path, source, true, Durability::Full)
    }

    /// Like [`Self::write`], for a file that can be made again from others,
    /// as a thumbnail can: still put in place whole by a rename, but never
    /// flushed to the disk, so a crash may lose it.
    pub fn write_cache(&self, path: &Path, source: &mut dyn Read) -> Result<(), DataDirError> {
        self.write_with_mode(path, source, false, Durability::Cache)
    }

    fn write_with_mode(
        &self,
        path: &Path,
        source: &mut dyn Read,
        private: bool,
        durability: Durability,
    ) -> Result<(), DataDirError> {
        let folder = self.folder_of(path)?;
        let internal = self.user.with_file_name("_taverne");
        let mut reservation = self
            .disk_quota
            .as_deref()
            .map(|quota| quota.reserve(&self.user, &internal, path))
            .transpose()?;
        let temp = folder.join(temp_name());
        let target = watch::classify(&self.user, path);
        let hash = target.as_ref().is_some_and(Target::is_chat) && self.tracker.observing();
        let write = Writing {
            private,
            hash,
            durability,
        };
        let done = fs::create_dir_all(folder)
            .map_err(|source| DataDirError::Io {
                path: path.to_path_buf(),
                source,
            })
            .and_then(|()| write.replace(&temp, path, folder, source, reservation.as_mut()));
        let revision = match done {
            Ok(revision) => revision,
            Err(error) => {
                drop(fs::remove_file(&temp));
                return Err(error);
            }
        };
        if let Some(reserved) = reservation {
            reserved.commit(path);
        }
        if let Some(target) = target {
            self.tracker.record(target, || revision);
        }
        Ok(())
    }

    /// Moves `from` to `to`, both under the user folder, and records the
    /// change for both paths.
    pub fn rename(&self, from: &Path, to: &Path) -> Result<(), DataDirError> {
        self.folder_of(from)?;
        self.folder_of(to)?;
        self.release(to, || fs::rename(from, to))
            .map_err(|source| DataDirError::Io {
                path: from.to_path_buf(),
                source,
            })?;
        let old = watch::classify(&self.user, from);
        let new = watch::classify(&self.user, to);
        self.tracker.record_rename(old, new, || watch::revision(to));
        Ok(())
    }

    /// Removes the file at `path`, which must lie under the user folder.
    pub fn remove_file(&self, path: &Path) -> Result<(), DataDirError> {
        self.folder_of(path)?;
        self.release(path, || fs::remove_file(path))
            .map_err(|source| DataDirError::Io {
                path: path.to_path_buf(),
                source,
            })?;
        if let Some(target) = watch::classify(&self.user, path) {
            self.tracker.record(target, || None);
        }
        Ok(())
    }

    /// Removes the folder at `path` and everything in it, under the user
    /// folder.
    pub fn remove_dir_all(&self, path: &Path) -> Result<(), DataDirError> {
        self.folder_of(path)?;
        let children = if self.tracker.observing() {
            watch::inside(path, 2)
        } else {
            Vec::new()
        };
        self.release(path, || fs::remove_dir_all(path))
            .map_err(|source| DataDirError::Io {
                path: path.to_path_buf(),
                source,
            })?;
        for child in &children {
            if let Some(target) = watch::classify(&self.user, child) {
                self.tracker.record(target, || None);
            }
        }
        if let Some(target) = watch::classify(&self.user, path) {
            self.tracker.record(target, || None);
        }
        Ok(())
    }

    /// The cards of the data folder: the `.png` files of `characters`, sorted
    /// by name.
    pub fn cards(&self) -> Result<Vec<PathBuf>, DataDirError> {
        list(&self.path(Kind::Characters), "png")
    }

    /// The files of `kind`'s folder whose extension is `extension`, sorted by
    /// name. [`Kind::Chats`] holds a folder per card rather than files, so its
    /// files come from those folders, every chat of every card. A folder that
    /// was never written to holds no file.
    pub fn files(&self, kind: Kind, extension: &str) -> Result<Vec<PathBuf>, DataDirError> {
        let folder = self.path(kind);
        if kind != Kind::Chats {
            return list(&folder, extension);
        }
        let mut found = Vec::new();
        for card in folders(&folder)? {
            found.extend(list(&card, extension)?);
        }
        Ok(found)
    }

    /// The presets `kind` holds: the `.json` files of its folder, sorted by
    /// file name. A folder SillyTavern never wrote to holds none.
    pub fn presets(&self, kind: Kind) -> Result<Vec<PathBuf>, DataDirError> {
        list(&self.path(kind), "json")
    }

    /// The chats of the card whose file is `<card>.png`: the `.jsonl` files of
    /// `chats/<card>`, sorted by name. A card that was never chatted with has
    /// no such folder, and no chats.
    pub fn chats(&self, card: &str) -> Result<Vec<PathBuf>, DataDirError> {
        list(&self.file(Kind::Chats, &[card])?, "jsonl")
    }

    fn release(&self, path: &Path, remove: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
        match self.disk_quota.as_deref() {
            Some(quota) => quota.release(path, remove),
            None => remove(),
        }
    }

    fn folder_of<'a>(&self, path: &'a Path) -> Result<&'a Path, DataDirError> {
        let inside = path
            .strip_prefix(&self.user)
            .is_ok_and(|under| names_only(under) && under.file_name().is_some());
        path.parent()
            .filter(|_| inside)
            .ok_or_else(|| DataDirError::Outside(path.to_path_buf()))
    }
}

fn names_only(path: &Path) -> bool {
    path.components()
        .all(|part| matches!(part, Component::Normal(_)))
}

fn temp_name() -> String {
    format!(".{}.tmp", secrets::id())
}

/// How surely a written file survives a crash.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Durability {
    /// The file and its folder are flushed to the disk before the write ends.
    Full,
    /// The file is flushed, its folder is left for the caller to flush once
    /// for many files.
    Folder,
    /// Nothing is flushed.
    Cache,
}

struct Writing {
    private: bool,
    hash: bool,
    durability: Durability,
}

impl Writing {
    fn replace(
        &self,
        temp: &Path,
        path: &Path,
        folder: &Path,
        source: &mut dyn Read,
        reserved: Option<&mut Reservation<'_>>,
    ) -> Result<Option<String>, DataDirError> {
        let io_err = |source| DataDirError::Io {
            path: path.to_path_buf(),
            source,
        };
        let mut file = create_temp(temp, self.private).map_err(io_err)?;
        let revision = if self.hash {
            let mut digest = DigestWriter {
                file: &mut file,
                hasher: Sha256::new(),
            };
            copy_stream(source, &mut digest, reserved, path)?;
            Some(Revision::from_digest(&digest.hasher.finalize()).to_string())
        } else {
            copy_stream(source, &mut file, reserved, path)?;
            None
        };
        if self.durability != Durability::Cache {
            file.sync_all().map_err(io_err)?;
        }
        drop(file);
        fs::rename(temp, path).map_err(io_err)?;
        if self.durability == Durability::Full {
            sync_folder(folder).map_err(io_err)?;
        }
        Ok(revision)
    }
}

fn copy_stream(
    source: &mut dyn Read,
    dest: &mut dyn Write,
    reserved: Option<&mut Reservation<'_>>,
    path: &Path,
) -> Result<(), DataDirError> {
    match reserved {
        Some(reserved) => quota::copy_bounded(source, dest, reserved, path),
        None => {
            io::copy(source, dest).map_err(|source| DataDirError::Io {
                path: path.to_path_buf(),
                source,
            })?;
            Ok(())
        }
    }
}

struct DigestWriter<'a> {
    file: &'a mut File,
    hasher: Sha256,
}

impl Write for DigestWriter<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let written = self.file.write(buf)?;
        self.hasher.update(&buf[..written]);
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

#[cfg(unix)]
fn create_temp(temp: &Path, private: bool) -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;

    let mut open = OpenOptions::new();
    open.write(true).create_new(true);
    if private {
        open.mode(0o600);
    }
    open.open(temp)
}

#[cfg(not(unix))]
fn create_temp(temp: &Path, _private: bool) -> io::Result<File> {
    OpenOptions::new().write(true).create_new(true).open(temp)
}

#[cfg(unix)]
fn sync_folder(folder: &Path) -> io::Result<()> {
    File::open(folder)?.sync_all()
}

#[cfg(not(unix))]
fn sync_folder(_folder: &Path) -> io::Result<()> {
    Ok(())
}

fn entries(folder: &Path) -> Result<Vec<PathBuf>, DataDirError> {
    let read = match fs::read_dir(folder) {
        Ok(read) => read,
        Err(source) if source.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => {
            return Err(DataDirError::Io {
                path: folder.to_path_buf(),
                source,
            });
        }
    };
    let mut found = Vec::new();
    for entry in read {
        found.push(
            entry
                .map_err(|source| DataDirError::Io {
                    path: folder.to_path_buf(),
                    source,
                })?
                .path(),
        );
    }
    found.sort();
    Ok(found)
}

fn list(folder: &Path, extension: &str) -> Result<Vec<PathBuf>, DataDirError> {
    let mut found = entries(folder)?;
    found.retain(|path| {
        let named = path
            .extension()
            .is_some_and(|found| found.eq_ignore_ascii_case(extension));
        named && path.is_file()
    });
    Ok(found)
}

fn folders(folder: &Path) -> Result<Vec<PathBuf>, DataDirError> {
    let mut found = entries(folder)?;
    found.retain(|path| path.is_dir());
    Ok(found)
}
