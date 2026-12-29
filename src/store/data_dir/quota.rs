use std::fs;
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use super::DataDirError;

const COPY_BUFFER: usize = 64 * 1024;

/// A workspace-wide byte ceiling enforced across `default-user` and `_taverne`.
///
/// The mutex serializes quota-checked writes across clones of a [`super::DataDir`]
/// so concurrent writers cannot both measure the same free space and overshoot
/// the cap, and so one write's temp file is not counted against another write.
#[derive(Debug)]
pub(super) struct DiskQuota {
    max_bytes: u64,
    lock: Mutex<()>,
}

impl DiskQuota {
    pub(super) fn new(max_bytes: u64) -> Self {
        Self {
            max_bytes,
            lock: Mutex::new(()),
        }
    }

    pub(super) fn max_bytes(&self) -> u64 {
        self.max_bytes
    }

    /// Acquires the write serialization guard and computes the byte budget
    /// available for writing `target`, accounting for the bytes already
    /// occupied by `target` when overwriting it.
    pub(super) fn reserve<'a>(
        &'a self,
        user: &Path,
        internal: &Path,
        target: &Path,
    ) -> Result<(std::sync::MutexGuard<'a, ()>, u64), DataDirError> {
        let guard = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        let used = dir_bytes(user)?.saturating_add(dir_bytes(internal)?);
        let existing = file_bytes(target);
        let base = used.saturating_sub(existing);
        if base > self.max_bytes {
            return Err(DataDirError::QuotaExceeded {
                limit: self.max_bytes,
            });
        }
        Ok((guard, self.max_bytes - base))
    }
}

/// Copies from `source` into `dest`, stopping as soon as the bytes written
/// would pass `budget` without writing the overflowing chunk.
pub(super) fn copy_bounded(
    source: &mut dyn Read,
    dest: &mut dyn Write,
    budget: u64,
    limit: u64,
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
        if next > budget {
            return Err(DataDirError::QuotaExceeded { limit });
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
