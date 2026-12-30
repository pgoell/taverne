//! Reading the lorebooks of the data folder, and choosing the ones a chat
//! uses, as SillyTavern's `src/endpoints/worldinfo.js` reads them and its
//! `getGlobalLore`, `getCharacterLore` and `getChatLore` choose them
//! (<https://github.com/SillyTavern/SillyTavern/blob/release/public/scripts/world-info.js>).

mod settings;

pub use settings::{
    WorldInfoSettings, add_extra_book, extra_books, global, rename_character, rename_references,
    set_extra_books, set_global,
};

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};
use std::{fs, result};

use serde::Serialize;
use serde_json::Value;
use serde_json::ser::{PrettyFormatter, Serializer};

use super::data_dir::{DataDir, DataDirError, Kind};
use crate::format::card::Card;
use crate::prompt::world_info::book::{Book, Group};

/// SillyTavern writes a world file as `JSON.stringify(data, null, 4)` in
/// `src/endpoints/worldinfo.js`
/// (<https://github.com/SillyTavern/SillyTavern/blob/release/src/endpoints/worldinfo.js>),
/// which indents with four spaces and ends in no newline.
const INDENT: &[u8] = b"    ";

/// Why a lorebook could not be read or changed.
#[derive(Debug, thiserror::Error)]
pub enum WorldsError {
    #[error(transparent)]
    DataDir(#[from] DataDirError),
    #[error("a lorebook named {0:?} already exists")]
    Taken(String),
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("{}: {source}", path.display())]
    Json {
        path: PathBuf,
        source: serde_json::Error,
    },
}

type Result<T> = result::Result<T, WorldsError>;

/// The inputs that decide which lorebooks a turn loads.
pub struct Selection<'a> {
    pub cards: &'a [&'a Card],
    pub extra: &'a [String],
    pub chat_book: Option<&'a str>,
    pub persona_book: Option<&'a str>,
    pub global: &'a [String],
}

/// The lorebooks of a data folder: one book per `worlds/<name>.json`, and the
/// book a card carries.
pub struct Worlds<'a> {
    dir: &'a DataDir,
}

impl<'a> Worlds<'a> {
    pub fn new(dir: &'a DataDir) -> Self {
        Self { dir }
    }

    /// The name of every lorebook, sorted. A folder SillyTavern never wrote to
    /// holds none.
    pub fn names(&self) -> Result<Vec<String>> {
        let mut found: Vec<String> = self
            .dir
            .files(Kind::Worlds, "json")?
            .iter()
            .filter_map(|path| path.file_stem())
            .map(|stem| stem.to_string_lossy().into_owned())
            .collect();
        found.sort();
        Ok(found)
    }

    /// The lorebook file `name`, as the JSON it holds, and fails when no file
    /// of that name is there. [`Self::load`] reads the same file as a [`Book`],
    /// which keeps the fields taverne knows; this keeps every byte of it.
    pub fn stored(&self, name: &str) -> Result<Value> {
        let path = self.path(name)?;
        let bytes = fs::read(&path).map_err(|source| WorldsError::Io {
            path: path.clone(),
            source,
        })?;
        serde_json::from_slice(&bytes).map_err(|source| WorldsError::Json { path, source })
    }

    /// Writes `stored` as the lorebook `name`, over a lorebook of that name if
    /// there is one, with the bytes SillyTavern's own save would write.
    pub fn save(&self, name: &str, stored: &Value) -> Result<()> {
        let path = self.path(name)?;
        let mut bytes = Vec::new();
        let mut out = Serializer::with_formatter(&mut bytes, PrettyFormatter::with_indent(INDENT));
        stored
            .serialize(&mut out)
            .map_err(|source| WorldsError::Json {
                path: path.clone(),
                source,
            })?;
        self.dir.write(&path, &mut bytes.as_slice())?;
        Ok(())
    }

    /// Removes `worlds/<name>.json`. Fails with `NotFound` when no such book
    /// exists.
    pub fn delete(&self, name: &str) -> Result<()> {
        let path = self.path(name)?;
        self.dir.remove_file(&path).map_err(preserve_not_found)
    }

    /// Renames `worlds/<from>.json` to `worlds/<to>.json`, returning the
    /// sanitized new stem. Fails if the source is missing or the destination
    /// already exists.
    pub fn rename(&self, from: &str, to: &str) -> Result<String> {
        let old = self.path(from)?;
        if !old.is_file() {
            return Err(WorldsError::Io {
                path: old,
                source: io::ErrorKind::NotFound.into(),
            });
        }
        let new = self.path(to)?;
        let stem = self.file_name(to)?;
        if new != old && new.exists() && !same_file(&old, &new) {
            return Err(WorldsError::Taken(stem));
        }
        self.dir.rename(&old, &new).map_err(preserve_not_found)?;
        Ok(stem)
    }

    /// The sanitized file stem `name` is saved under on disk.
    pub fn file_name(&self, name: &str) -> Result<String> {
        let path = self.path(name)?;
        Ok(path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default())
    }

    /// Reads the book `name`, and fails when no file of that name is there.
    pub fn load(&self, name: &str, group: Group) -> Result<Book> {
        match self.read(name, group)? {
            Some(book) => Ok(book),
            None => Err(WorldsError::Io {
                path: self.path(name)?,
                source: io::ErrorKind::NotFound.into(),
            }),
        }
    }

    /// The books a chat's prompt draws on, in the order they are weighed in:
    /// the book the chat names, then the card's, then the global selection.
    pub fn selected(
        &self,
        card: Option<&Card>,
        chat_book: Option<&str>,
        global: &[String],
    ) -> Result<Vec<Book>> {
        let cards: Vec<&Card> = card.into_iter().collect();
        self.selected_for(&Selection {
            cards: &cards,
            extra: &[],
            chat_book,
            persona_book: None,
            global,
        })
    }

    /// The books a turn draws on: chat-bound, every active character's primary
    /// and extra books, the active persona's book, the global selection, and
    /// any embedded `character_book` not already loaded as a file.
    pub fn selected_for(&self, selection: &Selection<'_>) -> Result<Vec<Book>> {
        let mut wanted = Vec::new();
        if let Some(name) = selection.chat_book.filter(|name| !name.is_empty()) {
            wanted.push((name, Group::Chat));
        }
        if let Some(name) = selection.persona_book.filter(|name| !name.is_empty())
            && !claimed(name, selection.chat_book, selection.global)
        {
            wanted.push((name, Group::Persona));
        }
        for card in selection.cards {
            let world = card.extensions.world.as_str();
            if !world.is_empty() && !claimed(world, selection.chat_book, selection.global) {
                wanted.push((world, Group::Character));
            }
        }
        for name in selection.extra {
            if !name.is_empty() && !claimed(name, selection.chat_book, selection.global) {
                wanted.push((name.as_str(), Group::Character));
            }
        }
        wanted.extend(
            selection
                .global
                .iter()
                .map(|name| (name.as_str(), Group::Global)),
        );

        let mut books = Vec::new();
        let mut taken = HashSet::new();
        let mut taken_files = HashSet::new();
        for (name, group) in wanted {
            if name.is_empty() || taken.contains(name) {
                continue;
            }
            let canonical = self.file_name(name).ok();
            if canonical
                .as_deref()
                .is_some_and(|file| taken_files.contains(file))
            {
                continue;
            }
            if let Some(book) = self.read(name, group)? {
                taken.insert(book.name.clone());
                if let Some(file) = canonical {
                    taken_files.insert(file);
                }
                books.push(book);
            }
        }
        for card in selection.cards {
            let Some(book) = embedded(card) else {
                continue;
            };
            let unnamed = card
                .character_book
                .as_ref()
                .and_then(|raw| raw.get("name"))
                .and_then(Value::as_str)
                .is_none_or(str::is_empty);
            let book_file = self.file_name(&book.name).ok();
            let imported_default = format!("{}'s Lorebook", card.name);
            let default_file = self.file_name(&imported_default).ok();
            let already_loaded = taken.contains(book.name.as_str())
                || book_file
                    .as_deref()
                    .is_some_and(|file| taken_files.contains(file))
                || (unnamed
                    && (taken.contains(imported_default.as_str())
                        || default_file
                            .as_deref()
                            .is_some_and(|file| taken_files.contains(file))));
            if already_loaded {
                continue;
            }
            taken.insert(book.name.clone());
            if let Some(file) = book_file {
                taken_files.insert(file);
            }
            let at = books
                .iter()
                .filter(|held| held.group <= Group::Character)
                .count();
            books.insert(at, book);
        }
        Ok(books)
    }

    fn read(&self, name: &str, group: Group) -> Result<Option<Book>> {
        let path = self.path(name)?;
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(source) if source.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(source) => return Err(WorldsError::Io { path, source }),
        };
        let raw: Value =
            serde_json::from_slice(&bytes).map_err(|source| WorldsError::Json { path, source })?;
        Ok(Some(Book::read(name, group, &raw)))
    }

    fn path(&self, name: &str) -> Result<PathBuf> {
        Ok(self.dir.file(Kind::Worlds, &[&format!("{name}.json")])?)
    }
}

/// The book the card carries, when it holds one with entries.
fn embedded(card: &Card) -> Option<Book> {
    let book =
        Book::from_character_book(&card.name, Group::Character, card.character_book.as_ref()?);
    (!book.entries.is_empty()).then_some(book)
}

fn claimed(name: &str, chat_book: Option<&str>, global: &[String]) -> bool {
    chat_book == Some(name) || global.iter().any(|selected| selected == name)
}

fn preserve_not_found(error: DataDirError) -> WorldsError {
    match error {
        DataDirError::Io { path, source } => WorldsError::Io { path, source },
        other => other.into(),
    }
}

#[cfg(unix)]
fn same_file(left: &Path, right: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (fs::metadata(left), fs::metadata(right)) {
        (Ok(a), Ok(b)) => a.dev() == b.dev() && a.ino() == b.ino(),
        _ => false,
    }
}

#[cfg(not(unix))]
fn same_file(left: &Path, right: &Path) -> bool {
    left.to_string_lossy()
        .eq_ignore_ascii_case(&right.to_string_lossy())
}
