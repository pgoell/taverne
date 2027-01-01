use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Cursor, Read, Write};
use std::path::{Path, PathBuf};

use serde::Serialize;
use utoipa::ToSchema;
use zip::read::ZipFile;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::store::data_dir::{
    DataDir, DataDirError, Kind, USER, quota, safe_name, sync_folder, temp_name,
};

/// Default upper bound on file count in one workspace archive.
pub const MAX_ENTRIES: usize = 10_000;

/// Default upper bound on one uncompressed file in a workspace archive (64 MiB).
pub const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;

/// Default upper bound on total uncompressed bytes across one workspace archive (512 MiB).
pub const MAX_TOTAL_BYTES: u64 = 512 * 1024 * 1024;

const COPY_BUF: usize = 16 * 1024;
const MAC_FORK: &str = "__MACOSX";
const SYMLINK_MASK: u32 = 0o170000;
const SYMLINK_BITS: u32 = 0o120000;

const ALREADY_COMPRESSED: [&str; 11] = [
    "png", "jpg", "jpeg", "webp", "gif", "avif", "mp3", "mp4", "webm", "ogg", "zip",
];

/// Bounds enforced when exporting or importing a workspace archive.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Limits {
    pub max_entries: usize,
    pub max_file_bytes: u64,
    pub max_total_bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_entries: MAX_ENTRIES,
            max_file_bytes: MAX_FILE_BYTES,
            max_total_bytes: MAX_TOTAL_BYTES,
        }
    }
}

/// Summary of what [`import_zip`] wrote into `default-user` and what it
/// skipped.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, ToSchema)]
pub struct ImportReport {
    /// Files written into the user folder.
    pub imported: usize,
    /// Non-directory archive entries skipped (`secrets.json`, hidden files,
    /// macOS resource forks, symlinks, or paths outside SillyTavern's user
    /// folders).
    pub skipped: usize,
    /// Total uncompressed bytes written across all imported files.
    pub bytes: u64,
}

/// Why exporting or importing a workspace archive failed.
#[derive(Debug, thiserror::Error)]
pub enum ArchiveError {
    #[error("the upload is not a readable zip archive")]
    InvalidArchive,
    #[error("the archive contains an unsafe path")]
    UnsafePath,
    #[error("the archive holds more than {limit} entries")]
    TooManyEntries { limit: usize },
    #[error("a file in the archive exceeds the {limit} byte limit")]
    FileTooLarge { limit: u64 },
    #[error("the archive exceeds the {limit} byte limit")]
    ArchiveTooLarge { limit: u64 },
    #[error("the archive could not be written: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error(transparent)]
    Data(#[from] DataDirError),
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    /// The import failed while it put the unpacked files in place, so some of
    /// the user folder's files may be the archive's already.
    #[error("the import stopped partway: {0}")]
    HalfPlaced(Box<Self>),
}

/// Exports `default-user/` into a portable SillyTavern `.zip` archive using
/// default size limits. Excludes `secrets.json`, `_taverne/`, hidden dotfiles,
/// `.tmp` files, and symlinks.
pub fn export_zip(data: &DataDir) -> Result<Vec<u8>, ArchiveError> {
    export_zip_with_limits(data, Limits::default())
}

/// Exports `default-user/` into a `.zip` archive enforcing `limits`.
pub fn export_zip_with_limits(data: &DataDir, limits: Limits) -> Result<Vec<u8>, ArchiveError> {
    let mut state = Exporter {
        writer: ZipWriter::new(Cursor::new(Vec::new())),
        limits,
        entries: 0,
        total_bytes: 0,
    };
    let user_dir = data.user();
    match fs::symlink_metadata(user_dir) {
        Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => {
            state.walk(user_dir, USER, 0)?;
        }
        Ok(_) => {}
        Err(source) if source.kind() == io::ErrorKind::NotFound => {}
        Err(source) => {
            return Err(ArchiveError::Io {
                path: user_dir.to_path_buf(),
                source,
            });
        }
    }
    Ok(state.writer.finish()?.into_inner())
}

/// Imports a SillyTavern `.zip` archive into `default-user/` using default
/// security and decompression limits.
pub fn import_zip(data: &DataDir, bytes: &[u8]) -> Result<ImportReport, ArchiveError> {
    import_zip_with_limits(data, bytes, Limits::default())
}

/// Imports a SillyTavern `.zip` archive into `default-user/` enforcing
/// `limits`. The whole archive is unpacked into a hidden folder beside the
/// user's own first, so one that turns out broken, too large or past the disk
/// quota replaces nothing.
pub fn import_zip_with_limits(
    data: &DataDir,
    bytes: &[u8],
    limits: Limits,
) -> Result<ImportReport, ArchiveError> {
    let mut archive =
        ZipArchive::new(Cursor::new(bytes)).map_err(|_| ArchiveError::InvalidArchive)?;
    if archive.len() > limits.max_entries {
        return Err(ArchiveError::TooManyEntries {
            limit: limits.max_entries,
        });
    }
    check_archive_paths(&mut archive)?;

    let staging = data.user().join(temp_name());
    let done = stage(data, &mut archive, limits, &staging).and_then(|(files, report)| {
        place(data, &staging, &files)?;
        Ok(report)
    });
    drop(fs::remove_dir_all(&staging));
    if let Some(mut quota) = data.hold_quota() {
        quota.forget();
    }
    done
}

/// Unpacks the archive's allowed entries under `staging` and answers their
/// paths, relative to the user folder.
fn stage(
    data: &DataDir,
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    limits: Limits,
    staging: &Path,
) -> Result<(BTreeSet<PathBuf>, ImportReport), ArchiveError> {
    let mut report = ImportReport::default();
    let mut files = BTreeSet::new();
    for index in 0..archive.len() {
        let entry = archive
            .by_index(index)
            .map_err(|_| ArchiveError::InvalidArchive)?;
        if entry.is_dir() {
            continue;
        }
        let Some(relative) = destination(&entry)? else {
            report.skipped += 1;
            continue;
        };
        let bytes = read_bounded(entry, limits, report.bytes)?;
        report.imported += 1;
        report.bytes = report.bytes.saturating_add(bytes.len() as u64);
        if let Some(quota) = data.disk_quota.as_deref()
            && report.bytes > quota.max_bytes
        {
            let limit = quota.max_bytes;
            return Err(DataDirError::QuotaExceeded { limit }.into());
        }
        let path = staging.join(&relative);
        write_staged(&path, &bytes).map_err(|source| ArchiveError::Io { path, source })?;
        files.insert(relative);
    }
    Ok((files, report))
}

fn write_staged(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut file = File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// Moves the staged `files` over the user folder's own, once the disk quota
/// has room for the outcome and every folder they go in is there.
fn place(data: &DataDir, staging: &Path, files: &BTreeSet<PathBuf>) -> Result<(), ArchiveError> {
    let mut moves: Vec<_> = files
        .iter()
        .map(|file| (staging.join(file), data.user().join(file)))
        .collect();
    let mut held = data.hold_quota();
    if let Some(quota) = &mut held {
        let replaced = moves.iter().map(|(_, to)| quota::file_bytes(to)).sum();
        quota.admit_staged(replaced)?;
        moves.sort_by_cached_key(|(from, to)| quota::file_bytes(from) > quota::file_bytes(to));
        quota.forget();
    }
    let folders: BTreeSet<_> = moves.iter().filter_map(|(_, to)| to.parent()).collect();
    for folder in &folders {
        fs::create_dir_all(folder).map_err(|source| ArchiveError::Io {
            path: folder.to_path_buf(),
            source,
        })?;
    }
    let moved = moves
        .iter()
        .try_for_each(|(from, to)| data.rename_held(from, to))
        .map_err(ArchiveError::from);
    drop(held);
    let synced = folders.iter().try_for_each(|folder| {
        sync_folder(folder).map_err(|source| ArchiveError::Io {
            path: folder.to_path_buf(),
            source,
        })
    });
    moved
        .and(synced)
        .map_err(|error| ArchiveError::HalfPlaced(Box::new(error)))
}

struct Exporter {
    writer: ZipWriter<Cursor<Vec<u8>>>,
    limits: Limits,
    entries: usize,
    total_bytes: u64,
}

impl Exporter {
    fn walk(&mut self, dir: &Path, prefix: &str, depth: usize) -> Result<(), ArchiveError> {
        let mut items = sorted_entries(dir, depth)?;
        items.sort_by(|left, right| left.0.cmp(&right.0));
        for (name, path) in items {
            let meta = fs::symlink_metadata(&path).map_err(|source| ArchiveError::Io {
                path: path.clone(),
                source,
            })?;
            if meta.file_type().is_symlink() {
                continue;
            }
            let archive_path = format!("{prefix}/{name}");
            if meta.is_dir() {
                self.walk(&path, &archive_path, depth + 1)?;
            } else if meta.is_file() {
                self.add_file(&path, &archive_path)?;
            }
        }
        Ok(())
    }

    fn add_file(&mut self, path: &Path, archive_path: &str) -> Result<(), ArchiveError> {
        if self.entries >= self.limits.max_entries {
            return Err(ArchiveError::TooManyEntries {
                limit: self.limits.max_entries,
            });
        }
        self.entries += 1;

        let options = SimpleFileOptions::default().compression_method(compression_for(path));
        self.writer.start_file(archive_path, options)?;

        let mut file = File::open(path).map_err(|source| ArchiveError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let mut buf = [0u8; COPY_BUF];
        let mut file_bytes = 0u64;
        loop {
            let read = file.read(&mut buf).map_err(|source| ArchiveError::Io {
                path: path.to_path_buf(),
                source,
            })?;
            if read == 0 {
                break;
            }
            let chunk = read as u64;
            file_bytes = file_bytes.saturating_add(chunk);
            if file_bytes > self.limits.max_file_bytes {
                return Err(ArchiveError::FileTooLarge {
                    limit: self.limits.max_file_bytes,
                });
            }
            self.total_bytes = self.total_bytes.saturating_add(chunk);
            if self.total_bytes > self.limits.max_total_bytes {
                return Err(ArchiveError::ArchiveTooLarge {
                    limit: self.limits.max_total_bytes,
                });
            }
            self.writer
                .write_all(&buf[..read])
                .map_err(|source| ArchiveError::Io {
                    path: path.to_path_buf(),
                    source,
                })?;
        }
        Ok(())
    }
}

fn sorted_entries(dir: &Path, depth: usize) -> Result<Vec<(String, PathBuf)>, ArchiveError> {
    let read = fs::read_dir(dir).map_err(|source| ArchiveError::Io {
        path: dir.to_path_buf(),
        source,
    })?;
    let mut items = Vec::new();
    for entry in read {
        let entry = entry.map_err(|source| ArchiveError::Io {
            path: dir.to_path_buf(),
            source,
        })?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if is_export_excluded(&name, depth) {
            continue;
        }
        items.push((name, entry.path()));
    }
    Ok(items)
}

fn is_export_excluded(name: &str, depth: usize) -> bool {
    name.starts_with('.')
        || name.ends_with(".tmp")
        || (depth == 0 && (name.eq_ignore_ascii_case("secrets.json") || name == "_taverne"))
}

fn compression_for(path: &Path) -> CompressionMethod {
    let compressed = path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            ALREADY_COMPRESSED
                .iter()
                .any(|known| ext.eq_ignore_ascii_case(known))
        });
    if compressed {
        CompressionMethod::Stored
    } else {
        CompressionMethod::Deflated
    }
}

fn check_archive_paths(archive: &mut ZipArchive<Cursor<&[u8]>>) -> Result<(), ArchiveError> {
    for index in 0..archive.len() {
        let file = archive
            .by_index_raw(index)
            .map_err(|_| ArchiveError::InvalidArchive)?;
        let raw = file.name().map_err(|_| ArchiveError::InvalidArchive)?;
        if is_unsafe_path(&raw) {
            return Err(ArchiveError::UnsafePath);
        }
    }
    Ok(())
}

fn is_unsafe_path(raw: &str) -> bool {
    if raw.contains('\0') || raw.starts_with('/') || raw.starts_with('\\') {
        return true;
    }
    let normalized = raw.replace('\\', "/");
    normalized
        .split('/')
        .any(|segment| segment == ".." || segment.contains(':'))
}

fn is_symlink<R: Read>(entry: &ZipFile<'_, R>) -> bool {
    entry.is_symlink()
        || entry
            .unix_mode()
            .is_some_and(|mode| (mode & SYMLINK_MASK) == SYMLINK_BITS)
}

/// Where under the user folder `entry` goes, or `None` for one an import
/// leaves out.
fn destination<R: Read>(entry: &ZipFile<'_, R>) -> Result<Option<PathBuf>, ArchiveError> {
    if is_symlink(entry) {
        return Ok(None);
    }
    let raw = entry.name().map_err(|_| ArchiveError::InvalidArchive)?;
    Ok(allowed_segments(&raw).map(PathBuf::from_iter))
}

fn read_bounded<R: Read>(
    entry: ZipFile<'_, R>,
    limits: Limits,
    so_far: u64,
) -> Result<Vec<u8>, ArchiveError> {
    let remaining = limits.max_total_bytes.saturating_sub(so_far);
    let cap = limits.max_file_bytes.min(remaining).saturating_add(1);
    let mut buf = Vec::new();
    entry
        .take(cap)
        .read_to_end(&mut buf)
        .map_err(|_| ArchiveError::InvalidArchive)?;
    let len = buf.len() as u64;
    if len > limits.max_file_bytes {
        return Err(ArchiveError::FileTooLarge {
            limit: limits.max_file_bytes,
        });
    }
    if so_far.saturating_add(len) > limits.max_total_bytes {
        return Err(ArchiveError::ArchiveTooLarge {
            limit: limits.max_total_bytes,
        });
    }
    Ok(buf)
}

fn allowed_segments(raw: &str) -> Option<Vec<String>> {
    let normalized = raw.replace('\\', "/");
    let trimmed = normalized.trim_start_matches("./");
    let parts: Vec<&str> = trimmed.split('/').collect();
    if parts.is_empty() || parts.iter().any(|part| !is_clean_segment(part)) {
        return None;
    }
    let relative = if parts.first() == Some(&USER) {
        &parts[1..]
    } else {
        &parts[..]
    };
    if !is_allowed_user_path(relative) {
        return None;
    }
    Some(relative.iter().map(|part| (*part).to_owned()).collect())
}

fn is_clean_segment(segment: &str) -> bool {
    !segment.is_empty()
        && segment != "."
        && segment != ".."
        && segment != MAC_FORK
        && !segment.starts_with('.')
        && !segment.ends_with(".tmp")
        && safe_name(segment).as_deref() == Some(segment)
}

fn is_allowed_user_path(relative: &[&str]) -> bool {
    match relative {
        ["settings.json"] | ["stats.json"] => true,
        [] | [_] => false,
        _ => Kind::ALL.iter().any(|kind| matches_kind(relative, *kind)),
    }
}

fn matches_kind(relative: &[&str], kind: Kind) -> bool {
    let mut prefix = kind.folder().split('/');
    let mut depth = 0usize;
    for expected in &mut prefix {
        if relative.get(depth).copied() != Some(expected) {
            return false;
        }
        depth += 1;
    }
    relative.len() > depth
}
