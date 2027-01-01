use std::collections::HashMap;
use std::io::{Cursor, Read};

use zip::ZipArchive;

use super::CardError;

/// The most one file of an archive may unpack to.
pub const LARGEST_ENTRY: u64 = 64 * 1024 * 1024;

/// The most every file taverne reads from one archive may unpack to together.
pub const LARGEST_ARCHIVE: u64 = 256 * 1024 * 1024;

/// Maximum number of entries or referenced assets accepted in one archive.
pub(super) const MAX_ENTRIES: usize = 4096;

const MAC_FORK: &str = "__MACOSX";

/// A ZIP archive, CharX or BYAF, read whole from memory. Opening it refuses an
/// archive any of whose files would unpack outside its folder, or which says
/// it unpacks past [`LARGEST_ARCHIVE`]; reading a file refuses one that turns
/// out larger than [`LARGEST_ENTRY`], whatever its header claimed.
pub(super) struct Archive<'a> {
    zip: ZipArchive<Cursor<&'a [u8]>>,
    names: Vec<String>,
    index: HashMap<String, usize>,
    unpacked: u64,
}

impl<'a> Archive<'a> {
    pub(super) fn open(bytes: &'a [u8]) -> Result<Self, CardError> {
        let mut zip = ZipArchive::new(Cursor::new(bytes))
            .map_err(|refused| CardError::Archive(refused.to_string()))?;
        if zip.len() > MAX_ENTRIES {
            return Err(CardError::Invalid("the archive holds too many files"));
        }
        let mut names = Vec::with_capacity(zip.len());
        let mut index = HashMap::with_capacity(zip.len());
        let mut claimed = 0u64;
        for pos in 0..zip.len() {
            let file = zip
                .by_index_raw(pos)
                .map_err(|refused| CardError::Archive(refused.to_string()))?;
            let raw = file
                .name()
                .map_err(|refused| CardError::Archive(refused.to_string()))?;
            let name = normalize(&raw)?;
            claimed = claimed.saturating_add(file.size());
            index.entry(name.clone()).or_insert(pos);
            names.push(name);
        }
        if claimed > LARGEST_ARCHIVE {
            return Err(CardError::TooLarge(LARGEST_ARCHIVE));
        }
        Ok(Self {
            zip,
            names,
            index,
            unpacked: 0,
        })
    }

    /// The file at `path`, compared after both are normalized, as
    /// SillyTavern's `extractFilesFromZipBuffer` finds a CharX asset.
    pub(super) fn exact(&mut self, path: &str) -> Result<Option<Vec<u8>>, CardError> {
        let wanted = normalize(path)?;
        let found = self.index.get(&wanted).copied();
        found.map(|index| self.read(index)).transpose()
    }

    /// The first file whose name ends in `path`, outside a macOS resource
    /// fork, as SillyTavern's `extractFileFromZipBuffer` finds `card.json` and
    /// every BYAF file.
    pub(super) fn ending(&mut self, path: &str) -> Result<Option<Vec<u8>>, CardError> {
        let wanted = normalize(path)?;
        let found = self
            .names
            .iter()
            .position(|name| name.ends_with(&wanted) && !name.starts_with(MAC_FORK));
        found.map(|index| self.read(index)).transpose()
    }

    fn read(&mut self, index: usize) -> Result<Vec<u8>, CardError> {
        let file = self
            .zip
            .by_index(index)
            .map_err(|refused| CardError::Archive(refused.to_string()))?;
        let mut bytes = Vec::new();
        file.take(LARGEST_ENTRY + 1)
            .read_to_end(&mut bytes)
            .map_err(|refused| CardError::Archive(refused.to_string()))?;
        let length = bytes.len() as u64;
        if length > LARGEST_ENTRY {
            return Err(CardError::TooLarge(LARGEST_ENTRY));
        }
        self.unpacked += length;
        if self.unpacked > LARGEST_ARCHIVE {
            return Err(CardError::TooLarge(LARGEST_ARCHIVE));
        }
        Ok(bytes)
    }
}

/// `path` as SillyTavern's `normalizeZipEntryPath` writes it: forward slashes,
/// no leading `./` or `/`, and every `.` and `..` resolved. A path that climbs
/// out of the archive's folder is refused, where SillyTavern skips the file.
pub(super) fn normalize(path: &str) -> Result<String, CardError> {
    let slashed = path.replace('\\', "/");
    let mut parts: Vec<&str> = Vec::new();
    for part in slashed.trim().split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Err(CardError::Outside(path.to_owned()));
                }
            }
            kept => parts.push(kept),
        }
    }
    Ok(parts.join("/"))
}
