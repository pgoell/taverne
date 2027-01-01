mod import;
/// Card sites a character is imported from by its URL.
pub mod sites;
/// The expression sprites in a character's own folder.
pub mod sprites;
/// How much each character was chatted with, as SillyTavern keeps it in
/// `stats.json`, and working it out again from the chats.
pub mod stats;

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

use jiff::Timestamp;
use jiff::tz::TimeZone;

use super::data_dir::{DataDir, DataDirError, Kind};
use super::pictures::{Album, AlbumError, Pictures};
use super::worlds::WorldsError;
use crate::format::card::{self, Card, CardError};

/// The picture a card created without one gets. SillyTavern puts
/// `public/img/ai4.png` in that card; taverne carries its own so that a new
/// card holds an image whatever else is installed.
const DEFAULT_PICTURE: &[u8] = include_bytes!("default-picture.png");

/// Why an operation on the characters folder turned out wrong.
#[derive(Debug, thiserror::Error)]
pub enum CharacterError {
    #[error(transparent)]
    Data(#[from] DataDirError),
    #[error("{}: {source}", path.display())]
    Card { path: PathBuf, source: CardError },
    #[error("the characters folder holds no {0:?}")]
    Missing(String),
    /// The PNG the caller handed in is no PNG, or holds no card where one was
    /// asked for.
    #[error("the file given: {0}")]
    Given(CardError),
    #[error(transparent)]
    Pictures(#[from] AlbumError),
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("the card {0:?} embeds no lorebook")]
    NoBook(String),
    #[error(transparent)]
    World(#[from] WorldsError),
}

/// What [`Characters::delete`] does with the character's chats.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Chats {
    Keep,
    Delete,
}

/// A card in the characters folder: the file `<stem>.png`, whose chats are the
/// `.jsonl` files of `chats/<stem>`.
#[derive(Clone, Debug, PartialEq)]
pub struct Character {
    pub stem: String,
    pub card: Card,
}

static FOLDER_LOCKS: LazyLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> =
    LazyLock::new(Mutex::default);

/// The characters folder of a data folder: one PNG per card, named after the
/// character. Every operation leaves the folder as SillyTavern's
/// `src/endpoints/characters.js` leaves it, so SillyTavern and taverne can
/// work on the same folder
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/characters.js>).
#[derive(Clone, Debug)]
pub struct Characters {
    data: DataDir,
    writing: Arc<Mutex<()>>,
}

impl Characters {
    /// The characters folder of `data`.
    pub fn new(data: DataDir) -> Self {
        let key = data.user().to_path_buf();
        let writing = {
            let mut locks = FOLDER_LOCKS.lock().unwrap_or_else(PoisonError::into_inner);
            Arc::clone(locks.entry(key).or_default())
        };
        Self { data, writing }
    }

    pub(super) fn writing(&self) -> MutexGuard<'_, ()> {
        self.writing.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Every card of the folder, sorted by file name. A `.png` that holds no
    /// card, or that cannot be read at all, is left out, as SillyTavern drops
    /// it from the list it sends its UI.
    pub fn list(&self) -> Result<Vec<Character>, CharacterError> {
        let mut found = Vec::new();
        for path in self.data.cards()? {
            let Some(stem) = stem_of(&path) else {
                continue;
            };
            let Ok(png) = fs::read(&path) else {
                continue;
            };
            let Ok(card) = card::read(&png) else {
                continue;
            };
            found.push(Character { stem, card });
        }
        Ok(found)
    }

    /// The card `<stem>.png` holds.
    pub fn read(&self, stem: &str) -> Result<Character, CharacterError> {
        self.read_unlocked(stem)
    }

    pub(super) fn read_unlocked(&self, stem: &str) -> Result<Character, CharacterError> {
        let path = self.picture(stem)?;
        let png = read_file(&path, stem)?;
        Ok(Character {
            stem: stem.to_owned(),
            card: card_of(&png, &path)?,
        })
    }

    /// Writes `card` as a new character and makes its chats folder, as
    /// SillyTavern's `/create` does
    /// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/characters.js#L1024>).
    /// The file is named after the card's name, with a number added when that
    /// file is taken, and the card is written with the `name`, `avatar`,
    /// `chat` and `create_date` SillyTavern fills in, all from one reading of
    /// the clock. `picture` is the PNG the card goes into, or a default
    /// picture when it is `None`. Fails when `picture` is no PNG, where
    /// SillyTavern falls back to its default picture.
    pub fn create(&self, card: &Card, picture: Option<&[u8]>) -> Result<Character, CharacterError> {
        let _writing = self.writing();
        let name = self.safe_name(&card.name)?;
        let stem = self.free_stem(&name)?;
        let path = self.picture(&stem)?;
        let fresh = fresh_card(card, &name, SystemTime::now());
        let png = given(picture.unwrap_or(DEFAULT_PICTURE), &fresh)?;
        self.data.write(&path, &mut &png[..])?;
        let folder = self.data.file(Kind::Chats, &[stem.as_str()])?;
        fs::create_dir_all(&folder).map_err(|source| CharacterError::Io {
            path: folder,
            source,
        })?;
        Ok(Character { stem, card: fresh })
    }

    /// Writes `card` into `<stem>.png`, keeping the picture. The card goes in
    /// as it is: a key SillyTavern keeps on the card, such as `chat` or
    /// `create_date`, survives because [`Card`] carries the keys it read, and
    /// a card built from nothing drops them, as a SillyTavern edit without
    /// them does.
    pub fn edit(&self, stem: &str, card: &Card) -> Result<(), CharacterError> {
        let _writing = self.writing();
        self.edit_unlocked(stem, card)
    }

    pub(super) fn edit_unlocked(&self, stem: &str, card: &Card) -> Result<(), CharacterError> {
        let path = self.picture(stem)?;
        let png = read_file(&path, stem)?;
        self.store(&path, &png_of(&png, card, &path)?)
    }

    /// Reads `<stem>.png`, applies `edit` to its card, and writes it back
    /// under the store's write lock so concurrent updates do not overwrite each
    /// other.
    pub fn change(
        &self,
        stem: &str,
        edit: impl FnOnce(&mut Card),
    ) -> Result<Character, CharacterError> {
        let _writing = self.writing();
        let path = self.picture(stem)?;
        let png = read_file(&path, stem)?;
        let mut card = card_of(&png, &path)?;
        edit(&mut card);
        self.store(&path, &png_of(&png, &card, &path)?)?;
        Ok(Character {
            stem: stem.to_owned(),
            card,
        })
    }

    /// Puts the card of `<stem>.png` into `picture` and writes it back under
    /// the same name, as a SillyTavern edit with a new image does, and drops
    /// the kept thumbnail of the old picture.
    pub fn set_picture(&self, stem: &str, picture: &[u8]) -> Result<(), CharacterError> {
        let _writing = self.writing();
        let found = self.read_unlocked(stem)?;
        let path = self.picture(stem)?;
        self.store(&path, &given(picture, &found.card)?)?;
        self.forget_thumbnail(stem)
    }

    /// The bytes of `<stem>.png` as the folder holds them, card and all.
    pub fn png(&self, stem: &str) -> Result<Vec<u8>, CharacterError> {
        read_file(&self.picture(stem)?, stem)
    }

    /// Creates a character from a PNG card, as SillyTavern's PNG import does
    /// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/characters.js#L899>):
    /// the card, every key it carries included, goes into `png` under a file
    /// named after it, as [`Self::create`] writes it, and is not a favourite.
    pub fn import(&self, png: &[u8]) -> Result<Character, CharacterError> {
        let mut card = card::read(png).map_err(CharacterError::Given)?;
        card.extensions.fav = false;
        self.create(&card, Some(png))
    }

    /// `<stem>.png` with the fields SillyTavern's export takes out of the card
    /// it hands out, `unsetPrivateFields`: not a favourite, and no `chat`
    /// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/characters.js#L557>).
    pub fn export(&self, stem: &str) -> Result<Vec<u8>, CharacterError> {
        let path = self.picture(stem)?;
        let png = read_file(&path, stem)?;
        let mut card = card_of(&png, &path)?;
        card.extensions.fav = false;
        card.unknown.remove("chat");
        png_of(&png, &card, &path)
    }

    /// `<stem>.png`'s card as SillyTavern's JSON export hands it out: no
    /// favourite, no `chat`, indented by four spaces.
    pub fn export_json(&self, stem: &str) -> Result<String, CharacterError> {
        Ok(card::to_json(&self.read(stem)?.card))
    }

    /// Copies `<stem>.png`, card and all, as SillyTavern's `/duplicate` does
    /// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/characters.js#L1601>):
    /// a stem that ends in `_<number>` is copied to the next number, any
    /// other to `<stem>_1`, counting up past the files the folder holds. The
    /// chats stay with the original.
    pub fn duplicate(&self, stem: &str) -> Result<Character, CharacterError> {
        let _writing = self.writing();
        let path = self.picture(stem)?;
        let png = read_file(&path, stem)?;
        let card = card_of(&png, &path)?;
        let (base, mut turn) = match stem.rsplit_once('_') {
            Some((base, number)) => match number.parse::<u64>() {
                Ok(found) => (base, found + 1),
                Err(_) => (stem, 1),
            },
            None => (stem, 1),
        };
        let mut copy = format!("{base}_{turn}");
        while self.picture(&copy)?.exists() {
            turn += 1;
            copy = format!("{base}_{turn}");
        }
        self.store(&self.picture(&copy)?, &png)?;
        Ok(Character { stem: copy, card })
    }

    /// Renames the character of `<stem>.png` to `name`: the card goes into a
    /// file named after `name`, with a number added when that file is taken,
    /// `chats/<stem>` becomes `chats/<new stem>` when no such folder is there
    /// yet, and the old PNG goes last. A run that stops halfway leaves the old
    /// file beside the new one rather than neither.
    pub fn rename(&self, stem: &str, name: &str) -> Result<Character, CharacterError> {
        let _writing = self.writing();
        let old = self.picture(stem)?;
        let png = read_file(&old, stem)?;
        let mut card = card_of(&png, &old)?;
        card.name = self.safe_name(name)?;
        let fresh = self.free_stem(&card.name)?;
        let path = self.picture(&fresh)?;
        self.store(&path, &png_of(&png, &card, &path)?)?;
        self.move_chats(stem, &fresh)?;
        self.data.remove_file(&old)?;
        self.forget_thumbnail(stem)?;
        Ok(Character { stem: fresh, card })
    }

    /// Removes `<stem>.png`, and `chats/<stem>` with everything in it when
    /// `chats` is [`Chats::Delete`]. The chats go before the PNG, so that a
    /// run which stops halfway leaves a character whose delete can be run
    /// again, never chats no card names any more. The card's kept thumbnail
    /// goes last.
    pub fn delete(&self, stem: &str, chats: Chats) -> Result<(), CharacterError> {
        let _writing = self.writing();
        let path = self.picture(stem)?;
        if !path.is_file() {
            return Err(CharacterError::Missing(stem.to_owned()));
        }
        if chats == Chats::Delete {
            let folder = self.data.file(Kind::Chats, &[stem])?;
            if folder.is_dir() {
                self.data.remove_dir_all(&folder)?;
            }
        }
        self.data.remove_file(&path)?;
        self.forget_thumbnail(stem)
    }

    /// Removes the kept thumbnail of `<stem>.png`, so a card that takes the
    /// name later starts without it.
    fn forget_thumbnail(&self, stem: &str) -> Result<(), CharacterError> {
        let named = format!("{stem}.png");
        Ok(Pictures::new(self.data.clone()).forget_thumbnail(Album::Characters, &named)?)
    }

    fn store(&self, path: &Path, png: &[u8]) -> Result<(), CharacterError> {
        self.data.write(path, &mut &png[..])?;
        Ok(())
    }

    fn picture(&self, stem: &str) -> Result<PathBuf, CharacterError> {
        let named = format!("{stem}.png");
        Ok(self.data.file(Kind::Characters, &[named.as_str()])?)
    }

    fn safe_name(&self, name: &str) -> Result<String, CharacterError> {
        let path = self.data.file(Kind::Characters, &[name])?;
        path.file_name()
            .map(|safe| safe.to_string_lossy().into_owned())
            .ok_or_else(|| DataDirError::Name(name.to_owned()).into())
    }

    /// The file stem SillyTavern's `getPngName` picks for `name`: the name
    /// itself, then the name with 1, 2 and so on behind it, until the folder
    /// holds no such PNG.
    fn free_stem(&self, name: &str) -> Result<String, CharacterError> {
        let mut stem = name.to_owned();
        let mut turn = 1u32;
        while self.picture(&stem)?.exists() {
            stem = format!("{name}{turn}");
            turn += 1;
        }
        Ok(stem)
    }

    fn move_chats(&self, from: &str, to: &str) -> Result<(), CharacterError> {
        let old = self.data.file(Kind::Chats, &[from])?;
        let new = self.data.file(Kind::Chats, &[to])?;
        if !old.is_dir() || new.exists() {
            return Ok(());
        }
        self.data.rename(&old, &new)?;
        Ok(())
    }
}

/// `when` in local time, as SillyTavern's `humanizedDateTime()` writes the
/// time in a chat name: `2026-01-05@09h03m07s042ms`, every field padded, the
/// milliseconds to three digits
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/util.js#L553>).
/// A `when` outside the years a calendar holds reads as the Unix epoch.
pub fn humanized_time(when: SystemTime) -> String {
    let local = zoned(when, TimeZone::system());
    format!(
        "{:02}-{:02}-{:02}@{:02}h{:02}m{:02}s{:03}ms",
        local.year(),
        local.month(),
        local.day(),
        local.hour(),
        local.minute(),
        local.second(),
        local.millisecond(),
    )
}

/// `when` in UTC, as JavaScript's `Date.prototype.toISOString` writes it:
/// `2026-01-05T09:03:07.042Z`, with the milliseconds always there. This is
/// what SillyTavern puts in a card's `create_date`
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/characters.js#L742>).
/// A `when` outside the years a calendar holds reads as the Unix epoch.
pub fn iso_time(when: SystemTime) -> String {
    let utc = zoned(when, TimeZone::UTC);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        utc.year(),
        utc.month(),
        utc.day(),
        utc.hour(),
        utc.minute(),
        utc.second(),
        utc.millisecond(),
    )
}

fn zoned(when: SystemTime, zone: TimeZone) -> jiff::ZonedDateTime {
    Timestamp::try_from(when)
        .unwrap_or_default()
        .to_zoned_datetime(zone)
}

/// The card SillyTavern's `charaFormatData` builds for a new character: the
/// sanitized name, `avatar` of `none`, and the `chat` name it reads the clock
/// for
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/characters.js#L589>),
/// with the `create_date` its own write paths add.
fn fresh_card(card: &Card, name: &str, when: SystemTime) -> Card {
    let mut fresh = card.clone();
    fresh.name = name.to_owned();
    fresh.unknown.insert("avatar".to_owned(), "none".into());
    fresh.unknown.insert(
        "chat".to_owned(),
        format!("{name} - {}", humanized_time(when)).into(),
    );
    fresh
        .unknown
        .insert("create_date".to_owned(), iso_time(when).into());
    fresh
}

fn stem_of(path: &Path) -> Option<String> {
    Some(path.file_stem()?.to_string_lossy().into_owned())
}

fn card_of(png: &[u8], path: &Path) -> Result<Card, CharacterError> {
    card::read(png).map_err(|source| CharacterError::Card {
        path: path.to_path_buf(),
        source,
    })
}

fn png_of(picture: &[u8], card: &Card, path: &Path) -> Result<Vec<u8>, CharacterError> {
    card::write(picture, card).map_err(|source| CharacterError::Card {
        path: path.to_path_buf(),
        source,
    })
}

fn given(picture: &[u8], card: &Card) -> Result<Vec<u8>, CharacterError> {
    card::write(picture, card).map_err(CharacterError::Given)
}

fn read_file(path: &Path, stem: &str) -> Result<Vec<u8>, CharacterError> {
    fs::read(path).map_err(|source| match source.kind() {
        io::ErrorKind::NotFound => CharacterError::Missing(stem.to_owned()),
        _ => CharacterError::Io {
            path: path.to_path_buf(),
            source,
        },
    })
}
