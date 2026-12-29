use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::ser::{PrettyFormatter, Serializer};
use serde_json::{Map, Value};

use crate::store::data_dir::{DataDir, DataDirError, Kind};

const EXTENSION: &str = ".json";

const INDENT: &[u8] = b"    ";

/// Why a preset folder turned a request down.
#[derive(Debug, thiserror::Error)]
pub enum PresetError {
    #[error(transparent)]
    Data(#[from] DataDirError),
    #[error("no preset {0:?}")]
    Missing(String),
    #[error("a preset {0:?} is already there")]
    Taken(String),
    #[error("{0:?} is the name {1:?} already has")]
    Same(String, String),
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("{}: {source}", path.display())]
    Json {
        path: PathBuf,
        source: serde_json::Error,
    },
}

/// The presets of one [`Kind`], each a `.json` file named after the preset.
///
/// Files are named and written as SillyTavern's `src/endpoints/presets.js`
/// does (<https://github.com/SillyTavern/SillyTavern/blob/release/src/endpoints/presets.js>):
/// the name is sanitized and `.json` added, and the bytes are what
/// `JSON.stringify(preset, null, 4)` gives, so SillyTavern reading the file
/// back sees no change of its own making.
///
/// A preset is a [`Map`], the keys of the file in the order the file holds
/// them. [`super::text_completion`] and [`super::sysprompt`] give that map a
/// shape; this folder keeps it whole.
pub struct Folder<'a> {
    data: &'a DataDir,
    kind: Kind,
}

impl<'a> Folder<'a> {
    /// The presets of `kind` in `data`.
    pub fn new(data: &'a DataDir, kind: Kind) -> Self {
        Self { data, kind }
    }

    /// The name of every preset, sorted. A folder SillyTavern never wrote to
    /// holds no presets.
    pub fn names(&self) -> Result<Vec<String>, PresetError> {
        let files = self.data.presets(self.kind)?;
        let mut found: Vec<String> = files
            .iter()
            .filter_map(|path| path.file_stem())
            .map(|stem| stem.to_string_lossy().into_owned())
            .collect();
        found.sort();
        Ok(found)
    }

    /// The preset `name`, as the file holds it.
    pub fn read(&self, name: &str) -> Result<Map<String, Value>, PresetError> {
        let path = self.file(name)?;
        let bytes = fs::read(&path).map_err(|source| gone(&path, name, source))?;
        serde_json::from_slice(&bytes).map_err(|source| PresetError::Json { path, source })
    }

    /// Writes `fields` as the preset `name`, over a preset of that name if
    /// there is one.
    pub fn save(&self, name: &str, fields: &Map<String, Value>) -> Result<(), PresetError> {
        let path = self.file(name)?;
        let bytes = pretty(fields).map_err(|source| PresetError::Json {
            path: path.clone(),
            source,
        })?;
        self.data.write(&path, &mut bytes.as_slice())?;
        Ok(())
    }

    /// Moves the preset `from` to the name `to`, by writing it under `to` and
    /// deleting `from`, as SillyTavern's `renamePreset` does
    /// (<https://github.com/SillyTavern/SillyTavern/blob/release/public/scripts/preset-manager.js>).
    ///
    /// Refuses two names that differ only in case, which on a filesystem that
    /// ignores case name one file, where the delete would take the write with
    /// it. Refuses a `to` that is already there, which SillyTavern's own
    /// rename writes over.
    pub fn rename(&self, from: &str, to: &str) -> Result<(), PresetError> {
        let (old, new) = (self.file(from)?, self.file(to)?);
        if one_file(&old, &new) {
            return Err(PresetError::Same(to.to_owned(), from.to_owned()));
        }
        let fields = self.read(from)?;
        let taken = fs::exists(&new).map_err(|source| PresetError::Io { path: new, source })?;
        if taken {
            return Err(PresetError::Taken(to.to_owned()));
        }
        self.save(to, &fields)?;
        self.delete(from)
    }

    /// Deletes the preset `name`, or reports [`PresetError::Missing`] when
    /// there is none, as SillyTavern's delete answers 404.
    pub fn delete(&self, name: &str) -> Result<(), PresetError> {
        let path = self.file(name)?;
        self.data.remove_file(&path).map_err(|error| {
            if error.is_not_found() {
                PresetError::Missing(name.to_owned())
            } else {
                error.into()
            }
        })
    }

    fn file(&self, name: &str) -> Result<PathBuf, PresetError> {
        let mut path = self.data.file(self.kind, &[name])?;
        path.as_mut_os_string().push(EXTENSION);
        Ok(path)
    }
}

fn pretty(fields: &Map<String, Value>) -> Result<Vec<u8>, serde_json::Error> {
    let mut bytes = Vec::new();
    let mut out = Serializer::with_formatter(&mut bytes, PrettyFormatter::with_indent(INDENT));
    fields.serialize(&mut out)?;
    Ok(bytes)
}

fn gone(path: &Path, name: &str, source: io::Error) -> PresetError {
    if source.kind() == io::ErrorKind::NotFound {
        return PresetError::Missing(name.to_owned());
    }
    PresetError::Io {
        path: path.to_path_buf(),
        source,
    }
}

fn one_file(old: &Path, new: &Path) -> bool {
    let name = |path: &Path| {
        path.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase()
    };
    name(old) == name(new)
}
