use std::fs;
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

use super::DataDirError;

const COPY_BUFFER: usize = 64 * 1024;

/// A workspace-wide byte ceiling enforced across `default-user` and `_taverne`.
///
/// The mutex serializes quota-checked writes across clones of a [`super::DataDir`]
/// so concurrent writers cannot both measure the same free space and overshoot
/// the cap, and so one write's temp file is not counted against another write.
/// It also holds the bytes of `default-user`, measured once and then kept up
/// to date by every write and removal through [`super::DataDir`]; `_taverne`,
/// which SQLite writes to directly, is measured on every write.
#[derive(Debug)]
pub(super) struct DiskQuota {
    max_bytes: u64,
    user_bytes: Mutex<Option<u64>>,
}

/// A granted write: the lock on the quota and the bytes the write may use.
pub(super) struct Reservation<'a> {
    user_bytes: MutexGuard<'a, Option<u64>>,
    user: &'a Path,
    internal: &'a Path,
    replaced: u64,
    budget: u64,
    limit: u64,
    measured: bool,
}

impl Reservation<'_> {
    /// Counts the bytes of the file now at `path`, which replaced the
    /// reserved one.
    pub(super) fn commit(mut self, path: &Path) {
        let written = file_bytes(path);
        if let Some(used) = self.user_bytes.as_mut() {
            *used = used.saturating_sub(self.replaced).saturating_add(written);
        }
    }

    /// The bytes the write may use, measured on the disk again the first
    /// time a kept total would turn it down; `written` bytes of it are in
    /// its temp file already.
    fn budget_past(&mut self, written: u64) -> Result<u64, DataDirError> {
        if self.measured {
            return Ok(self.budget);
        }
        self.measured = true;
        let used = dir_bytes(self.user)?.saturating_sub(written);
        *self.user_bytes = Some(used);
        let base = used
            .saturating_add(dir_bytes(self.internal)?)
            .saturating_sub(self.replaced);
        self.budget = self.limit.saturating_sub(base);
        if base > self.limit {
            return Err(DataDirError::QuotaExceeded { limit: self.limit });
        }
        Ok(self.budget)
    }
}

impl DiskQuota {
    pub(super) fn new(max_bytes: u64) -> Self {
        Self {
            max_bytes,
            user_bytes: Mutex::new(None),
        }
    }

    /// Acquires the write serialization guard and computes the byte budget
    /// available for writing `target`, accounting for the bytes already
    /// occupied by `target` when overwriting it. A total kept from earlier
    /// is measured again before a write is turned down, so files deleted
    /// behind taverne's back never refuse one.
    pub(super) fn reserve<'a>(
        &'a self,
        user: &'a Path,
        internal: &'a Path,
        target: &Path,
    ) -> Result<Reservation<'a>, DataDirError> {
        let mut user_bytes = self.lock();
        let measured = user_bytes.is_none();
        let used = match *user_bytes {
            Some(used) => used,
            None => *user_bytes.insert(dir_bytes(user)?),
        };
        let replaced = file_bytes(target);
        let base = used
            .saturating_add(dir_bytes(internal)?)
            .saturating_sub(replaced);
        let mut reserved = Reservation {
            user_bytes,
            user,
            internal,
            replaced,
            budget: self.max_bytes.saturating_sub(base),
            limit: self.max_bytes,
            measured,
        };
        if base > self.max_bytes {
            if measured {
                return Err(DataDirError::QuotaExceeded {
                    limit: self.max_bytes,
                });
            }
            reserved.budget_past(0)?;
        }
        Ok(reserved)
    }

    /// Runs `remove`, which deletes or overwrites `path`, under the quota
    /// lock, and takes the bytes `path` held off the kept total when it
    /// succeeds.
    pub(super) fn release<T, E>(
        &self,
        path: &Path,
        remove: impl FnOnce() -> Result<T, E>,
    ) -> Result<T, E> {
        let mut user_bytes = self.lock();
        let freed = bytes_at(path);
        let done = remove()?;
        *user_bytes = user_bytes
            .zip(freed)
            .map(|(used, freed)| used.saturating_sub(freed));
        Ok(done)
    }

    fn lock(&self) -> MutexGuard<'_, Option<u64>> {
        self.user_bytes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// Copies from `source` into `dest`, stopping as soon as the bytes written
/// would pass the budget of `reserved` without writing the overflowing chunk.
pub(super) fn copy_bounded(
    source: &mut dyn Read,
    dest: &mut dyn Write,
    reserved: &mut Reservation<'_>,
    path: &Path,
) -> Result<(), DataDirError> {
    let mut buf = [0u8; COPY_BUFFER];
    let mut written: u64 = 0;
    loop {
        let read = source.read(&mut buf).map_err(|source| DataDirError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        if read == 0 {
            return Ok(());
        }
        let next = written.saturating_add(u64::try_from(read).unwrap_or(u64::MAX));
        if next > reserved.budget && next > reserved.budget_past(written)? {
            return Err(DataDirError::QuotaExceeded {
                limit: reserved.limit,
            });
        }
        dest.write_all(&buf[..read])
            .map_err(|source| DataDirError::Io {
                path: path.to_path_buf(),
                source,
            })?;
        written = next;
    }
}

fn file_bytes(path: &Path) -> u64 {
    fs::symlink_metadata(path)
        .ok()
        .filter(fs::Metadata::is_file)
        .map_or(0, |meta| meta.len())
}

fn bytes_at(path: &Path) -> Option<u64> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(source) if source.kind() == io::ErrorKind::NotFound => return Some(0),
        Err(_) => return None,
    };
    if meta.is_dir() {
        dir_bytes(path).ok()
    } else {
        Some(if meta.is_file() { meta.len() } else { 0 })
    }
}

fn dir_bytes(root: &Path) -> Result<u64, DataDirError> {
    let mut stack = vec![root.to_path_buf()];
    let mut total: u64 = 0;
    while let Some(folder) = stack.pop() {
        let entries = match fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(source) if source.kind() == io::ErrorKind::NotFound => continue,
            Err(source) => {
                return Err(DataDirError::Io {
                    path: folder,
                    source,
                });
            }
        };
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(source) if source.kind() == io::ErrorKind::NotFound => continue,
                Err(source) => {
                    return Err(DataDirError::Io {
                        path: folder,
                        source,
                    });
                }
            };
            let path = entry.path();
            let meta = match fs::symlink_metadata(&path) {
                Ok(meta) => meta,
                Err(source) if source.kind() == io::ErrorKind::NotFound => continue,
                Err(source) => return Err(DataDirError::Io { path, source }),
            };
            if meta.is_file() {
                total = total.saturating_add(meta.len());
            } else if meta.is_dir() {
                stack.push(path);
            }
        }
    }
    Ok(total)
}
