use std::fs;
use std::io::Cursor;
use std::path::Path;
use std::time::SystemTime;

use image::ImageFormat;
use serde_json::Value;

use super::{Character, CharacterError, Characters, humanized_time, iso_time};
use crate::format::card::byaf::{self, Byaf, Image};
use crate::format::card::charx::{self, Asset, Place};
use crate::format::card::{self, CardError};
use crate::format::lorebook;
use crate::store::data_dir::{DataDir, Kind};
use crate::store::worlds::Worlds;

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const BYTE_ORDER_MARK: &[u8] = b"\xef\xbb\xbf";

impl Characters {
    /// Creates a character from a card file of any kind SillyTavern's
    /// `/import` takes, told apart by what the file holds: a PNG card, a JSON
    /// card, a BYAF archive or a CharX archive
    /// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/characters.js#L1560>).
    /// A BYAF archive brings its scenarios as chats, which `user` speaks in,
    /// its other pictures and its backgrounds; a CharX archive brings its
    /// sprites, backgrounds and other pictures. Fails on any other file, and
    /// on an archive that unpacks outside its folder or past
    /// [`card::LARGEST_ARCHIVE`].
    pub fn import_file(&self, bytes: &[u8], user: &str) -> Result<Character, CharacterError> {
        if bytes.starts_with(PNG_SIGNATURE) {
            return self.import(bytes);
        }
        let text = bytes.strip_prefix(BYTE_ORDER_MARK).unwrap_or(bytes);
        if let Ok(raw) = serde_json::from_slice::<Value>(text) {
            let card = card::from_json(&raw).map_err(CharacterError::Given)?;
            return self.create(&card, None);
        }
        match byaf::read(bytes) {
            Ok(found) => self.import_byaf(&found, user),
            Err(CardError::Lacks(_)) => self.import_charx(bytes),
            Err(refused) => Err(CharacterError::Given(refused)),
        }
    }

    /// Saves the lorebook the card of `<stem>.png` embeds as a lorebook file
    /// and links the card to it, as SillyTavern's "import embedded lorebook"
    /// does: the file is named after the book's `name`, else
    /// `<character>'s Lorebook`, over any lorebook of that name.
    pub fn import_world(&self, stem: &str) -> Result<Character, CharacterError> {
        let mut found = self.read(stem)?;
        let book = found
            .card
            .character_book
            .clone()
            .ok_or_else(|| CharacterError::NoBook(stem.to_owned()))?;
        let fallback = format!("{}'s Lorebook", found.card.name);
        let worlds = Worlds::new(&self.data);
        let candidate = book
            .get("name")
            .and_then(Value::as_str)
            .filter(|name| !name.is_empty());
        let saved_name = candidate
            .and_then(|name| worlds.file_name(name).ok())
            .filter(|name| !name.is_empty())
            .map(Ok)
            .unwrap_or_else(|| worlds.file_name(&fallback))?;
        worlds.save(&saved_name, &lorebook::from_character_book(&book))?;
        found.card.extensions.world = saved_name;
        self.edit(stem, &found.card)?;
        Ok(found)
    }

    fn import_charx(&self, bytes: &[u8]) -> Result<Character, CharacterError> {
        let found = charx::read(bytes).map_err(CharacterError::Given)?;
        let picture = found.icon.as_deref().and_then(as_png);
        let made = self.create(&found.card, picture.as_deref())?;
        for asset in &found.assets {
            self.store_asset(&made.card.name, asset)?;
        }
        Ok(made)
    }

    fn store_asset(&self, name: &str, asset: &Asset) -> Result<(), CharacterError> {
        let file = format!("{}.{}", asset.stem, asset.extension);
        let path = match asset.place {
            Place::Sprite => self.data.file(Kind::Characters, &[name, &file])?,
            Place::Background => self
                .data
                .file(Kind::Characters, &[name, "backgrounds", &file])?,
            Place::Gallery => self.data.file(Kind::UserImages, &[name, &file])?,
        };
        if asset.place != Place::Gallery {
            remove_same_stem(&self.data, &path, &asset.stem)?;
        }
        self.store(&path, &asset.bytes)
    }

    /// What SillyTavern's `importFromByaf` writes besides the card: a
    /// background per picture, a chat per scenario, the first of them the
    /// card's chat, and the character's other pictures beside its sprites.
    fn import_byaf(&self, found: &Byaf, user: &str) -> Result<Character, CharacterError> {
        let picture = found.images.first().and_then(|image| as_png(&image.bytes));
        let mut made = self.create(&found.card, picture.as_deref())?;
        let backgrounds = self.store_backgrounds(&made.stem, found)?;
        let now = SystemTime::now();
        let mut chats = Vec::new();
        for scenario in &found.scenarios {
            let background = found
                .background_of(scenario)
                .and_then(|index| backgrounds.get(index))
                .map_or("", String::as_str);
            chats.push(self.store_chat(&made, scenario, user, background, now)?);
        }
        if let Some(first) = chats.first() {
            made.card
                .unknown
                .insert("chat".to_owned(), first.clone().into());
            self.edit(&made.stem, &made.card)?;
        }
        for image in found.images.iter().skip(1) {
            self.store_icon(&made.card.name, image)?;
        }
        Ok(made)
    }

    fn store_backgrounds(&self, stem: &str, found: &Byaf) -> Result<Vec<String>, CharacterError> {
        let mut names = Vec::new();
        for background in &found.backgrounds {
            let first = background.paths.first().map_or("", String::as_str);
            let extension = Some(extension_of(first))
                .filter(|extension| !extension.is_empty())
                .unwrap_or(".png");
            let file = self.free_file(Kind::UserImages, stem, &format!("{stem}_bg"), extension)?;
            let path = self.data.file(Kind::UserImages, &[stem, &file])?;
            self.store(&path, &background.bytes)?;
            names.push(format!("/{}/{stem}/{file}", Kind::UserImages.folder()));
        }
        Ok(names)
    }

    fn store_chat(
        &self,
        made: &Character,
        scenario: &Value,
        user: &str,
        background: &str,
        now: SystemTime,
    ) -> Result<String, CharacterError> {
        let title = scenario
            .get("title")
            .and_then(Value::as_str)
            .filter(|title| !title.is_empty())
            .unwrap_or(&made.card.name);
        let named = format!("{title} - {} imported.jsonl", humanized_time(now));
        let path = self.data.file(Kind::Chats, &[&made.stem, &named])?;
        let text = byaf::chat(
            scenario,
            user,
            made.card.chat_name(),
            background,
            &iso_time(now),
        );
        self.store(&path, text.as_bytes())?;
        let file = path
            .file_name()
            .map(|file| file.to_string_lossy().into_owned());
        Ok(file
            .unwrap_or_default()
            .trim_end_matches(".jsonl")
            .to_owned())
    }

    fn store_icon(&self, name: &str, image: &Image) -> Result<(), CharacterError> {
        let extension = Some(extension_of(&image.file_name))
            .filter(|extension| !extension.is_empty())
            .unwrap_or(".png");
        let label = Some(image.label.as_str())
            .filter(|label| self.data.file(Kind::Characters, &[label]).is_ok())
            .unwrap_or("alt");
        let file = self.free_file(Kind::Characters, name, label, extension)?;
        let path = self.data.file(Kind::Characters, &[name, &file])?;
        self.store(&path, &image.bytes)
    }

    /// The first file `<base> (1)<extension>`, `<base> (2)<extension>` and so
    /// on that `folder` of `kind` does not hold, as SillyTavern's
    /// `getUniqueName` counts from one.
    fn free_file(
        &self,
        kind: Kind,
        folder: &str,
        base: &str,
        extension: &str,
    ) -> Result<String, CharacterError> {
        let mut turn = 1u32;
        loop {
            let file = format!("{base} ({turn}){extension}");
            if !self.data.file(kind, &[folder, &file])?.exists() {
                return Ok(file);
            }
            turn += 1;
        }
    }
}

/// `picture` as a PNG: as it is when it is one, else decoded and written
/// again, as SillyTavern turns any picture into the PNG its card goes into.
/// `None` for a picture taverne cannot decode, which leaves the default one.
fn as_png(picture: &[u8]) -> Option<Vec<u8>> {
    if picture.starts_with(PNG_SIGNATURE) {
        return Some(picture.to_vec());
    }
    let decoded = image::load_from_memory(picture).ok()?;
    let mut out = Cursor::new(Vec::new());
    decoded.write_to(&mut out, ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

/// The extension Node's `path.extname` finds, its dot included.
fn extension_of(path: &str) -> &str {
    let file = path.rsplit('/').next().unwrap_or_default();
    match file.rfind('.') {
        Some(dot) if dot > 0 => &file[dot..],
        _ => "",
    }
}

/// Removes every file beside `path` named `stem` with any extension, as
/// SillyTavern's sprite upload replaces a sprite.
fn remove_same_stem(data: &DataDir, path: &Path, stem: &str) -> Result<(), CharacterError> {
    let Some(folder) = path.parent() else {
        return Ok(());
    };
    let Ok(listed) = fs::read_dir(folder) else {
        return Ok(());
    };
    for found in listed.flatten() {
        let file = found.path();
        if file.is_file() && file.file_stem().is_some_and(|named| named == stem) {
            data.remove_file(&file)?;
        }
    }
    Ok(())
}
