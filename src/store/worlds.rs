//! Reading the lorebooks of the data folder, and choosing the ones a chat
//! uses, as SillyTavern's `src/endpoints/worldinfo.js` reads them and its
//! `getGlobalLore`, `getCharacterLore` and `getChatLore` choose them
//! (<https://github.com/SillyTavern/SillyTavern/blob/release/public/scripts/world-info.js>).

use std::collections::HashSet;
use std::io;
use std::path::PathBuf;
use std::{fs, result};

use serde::Serialize;
use serde_json::Value;
use serde_json::ser::{PrettyFormatter, Serializer};

use super::data_dir::{DataDir, DataDirError, Kind};
use super::settings::file::Settings;
use crate::format::card::Card;
use crate::prompt::world_info::book::{Book, Group};

/// SillyTavern writes a world file as `JSON.stringify(data, null, 4)` in
/// `src/endpoints/worldinfo.js`
/// (<https://github.com/SillyTavern/SillyTavern/blob/release/src/endpoints/worldinfo.js>),
/// which indents with four spaces and ends in no newline.
const INDENT: &[u8] = b"    ";

/// The lorebooks picked for every chat, `world_info.globalSelect` of
/// SillyTavern's `public/scripts/world-info.js`.
const GLOBAL: [&str; 2] = ["world_info", "globalSelect"];

/// Why a lorebook could not be read.
#[derive(Debug, thiserror::Error)]
pub enum WorldsError {
    #[error(transparent)]
    DataDir(#[from] DataDirError),
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("{}: {source}", path.display())]
    Json {
        path: PathBuf,
        source: serde_json::Error,
    },
}

type Result<T> = result::Result<T, WorldsError>;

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
    ///
    /// A card names a book in `extensions.world` and may carry one in
    /// `character_book`; the carried one comes second. A book the card names
    /// that the chat or the global selection already brings in is left to
    /// them, so that no entry is weighed twice, and so is a carried book whose
    /// name a selected file already has, which is the name SillyTavern imports
    /// it under. A name with no file is left out, because a card can name a
    /// book the folder does not hold.
    pub fn selected(
        &self,
        card: Option<&Card>,
        chat_book: Option<&str>,
        global: &[String],
    ) -> Result<Vec<Book>> {
        let world = card.map_or("", |card| card.extensions.world.as_str());
        let mut wanted = Vec::new();
        if let Some(name) = chat_book.filter(|name| !name.is_empty()) {
            wanted.push((name, Group::Chat));
        }
        if !world.is_empty() && !claimed(world, chat_book, global) {
            wanted.push((world, Group::Character));
        }
        wanted.extend(global.iter().map(|name| (name.as_str(), Group::Global)));

        let mut books = Vec::new();
        let mut taken = HashSet::new();
        for (name, group) in wanted {
            if !name.is_empty() && taken.insert(name) {
                books.extend(self.read(name, group)?);
            }
        }
        if let Some(book) = card
            .and_then(embedded)
            .filter(|book| !taken.contains(book.name.as_str()))
        {
            let at = books
                .iter()
                .filter(|book| book.group <= Group::Character)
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

/// The lorebooks picked for every chat, in the order the settings list them.
/// A name that is not text is left out.
pub fn global(settings: &Settings) -> Vec<String> {
    settings
        .at(&GLOBAL)
        .and_then(Value::as_array)
        .map(|names| {
            names
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// Picks the lorebooks every chat draws on, over whatever was picked before.
/// A name no file has is kept, as SillyTavern keeps one and leaves it out of
/// the prompt ([`Worlds::selected`]).
pub fn set_global(settings: &mut Settings, names: &[String]) {
    let picked = names.iter().map(|name| Value::from(name.as_str()));
    settings.set(&GLOBAL, picked.collect());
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
