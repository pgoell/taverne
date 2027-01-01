use std::borrow::Cow;
use std::fs;
use std::path::Path;
use std::time::SystemTime;

use serde_json::Value;

use super::{Character, CharacterError, Characters, humanized_time, iso_time};
use crate::format::card::byaf::{self, Byaf, Image};
use crate::format::card::charx::{self, Asset, Place};
use crate::format::card::{self, CardError};
use crate::format::{lorebook, picture};
use crate::store::data_dir::{DataDir, Kind, safe_name};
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
    /// `<character>'s Lorebook`, choosing a unique numbered name when a
    /// lorebook of that name already exists.
    pub fn import_world(&self, stem: &str) -> Result<Character, CharacterError> {
        let _writing = self.writing();
        let mut found = self.read_unlocked(stem)?;
        let book = found
            .card
            .character_book
            .clone()
            .ok_or_else(|| CharacterError::NoBook(stem.to_owned()))?;
        let converted = lorebook::from_character_book(&book).map_err(|_| {
            CharacterError::Given(CardError::Invalid(
                "the embedded lorebook has no valid entries",
            ))
        })?;
        let fallback = format!("{}'s Lorebook", found.card.name);
        let worlds = Worlds::new(&self.data);
        let candidate = book
            .get("name")
            .and_then(Value::as_str)
            .filter(|name| !name.is_empty());
        let base_name = candidate
            .and_then(|name| worlds.file_name(name).ok())
            .filter(|name| !name.is_empty())
            .map(Ok)
            .unwrap_or_else(|| worlds.file_name(&fallback))?;
        let saved_name = self.free_world_name(&worlds, &base_name)?;
        worlds.save(&saved_name, &converted)?;
        found.card.extensions.world = saved_name;
        self.edit_unlocked(stem, &found.card)?;
        Ok(found)
    }

    fn free_world_name(&self, worlds: &Worlds<'_>, base: &str) -> Result<String, CharacterError> {
        let mut candidate = base.to_owned();
        let mut turn = 1u32;
        loop {
            let file = format!("{candidate}.json");
            if !self.data.file(Kind::Worlds, &[&file])?.exists() {
                return Ok(worlds.file_name(&candidate)?);
            }
            candidate = format!("{base} ({turn})");
            turn += 1;
        }
    }

    fn import_charx(&self, bytes: &[u8]) -> Result<Character, CharacterError> {
        let found = charx::read(bytes).map_err(CharacterError::Given)?;
        let picture = found.icon.as_deref().and_then(as_png);
        let made = self.create(&found.card, picture.as_deref())?;
        for asset in &found.assets {
            self.store_asset(&made.stem, asset)?;
        }
        Ok(made)
    }

    fn store_asset(&self, stem: &str, asset: &Asset) -> Result<(), CharacterError> {
        let file = format!("{}.{}", asset.stem, asset.extension);
        let path = match asset.place {
            Place::Sprite => self.data.file(Kind::Characters, &[stem, &file])?,
            Place::Background => self
                .data
                .file(Kind::Characters, &[stem, "backgrounds", &file])?,
            Place::Gallery => self.data.file(Kind::UserImages, &[stem, &file])?,
        };
        self.store(&path, &asset.bytes)?;
        if asset.place != Place::Gallery {
            remove_same_stem(&self.data, &path, &asset.stem)?;
        }
        Ok(())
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
            self.store_icon(&made.stem, image)?;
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
            .and_then(safe_name)
            .unwrap_or_else(|| made.card.name.clone());
        let base = format!("{title} - {} imported", humanized_time(now));
        let path = self.free_chat_path(&made.stem, &base)?;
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

    fn free_chat_path(&self, stem: &str, base: &str) -> Result<std::path::PathBuf, CharacterError> {
        let first = self
            .data
            .file(Kind::Chats, &[stem, &format!("{base}.jsonl")])?;
        if !first.exists() {
            return Ok(first);
        }
        let file = self.free_file(Kind::Chats, stem, base, ".jsonl")?;
        Ok(self.data.file(Kind::Chats, &[stem, &file])?)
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

/// `picture` as a PNG: decode-validated and kept as-is when it is a valid PNG,
/// else decoded and re-encoded as PNG. `None` for a picture taverne cannot
/// decode within its size limits, which leaves the default one.
fn as_png(picture: &[u8]) -> Option<Vec<u8>> {
    picture::as_png(picture, None).ok().map(Cow::into_owned)
}

/// The extension Node's `path.extname` finds, its dot included.
fn extension_of(path: &str) -> &str {
    let file = path.rsplit('/').next().unwrap_or_default();
    match file.rfind('.') {
        Some(dot) if dot > 0 => &file[dot..],
        _ => "",
    }
}

/// Removes older sibling sprite pictures beside `path` named `stem` with a
/// recognized picture extension, leaving `path` itself and unrelated files
/// untouched.
fn remove_same_stem(data: &DataDir, path: &Path, stem: &str) -> Result<(), CharacterError> {
    let Some(folder) = path.parent() else {
        return Ok(());
    };
    let Ok(listed) = fs::read_dir(folder) else {
        return Ok(());
    };
    for found in listed.flatten() {
        let file = found.path();
        if file == path || !file.is_file() {
            continue;
        }
        let same_stem = file.file_stem().is_some_and(|named| named == stem);
        let owned_ext = file
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| {
                charx::PICTURES
                    .iter()
                    .any(|known| ext.eq_ignore_ascii_case(known))
            });
        if same_stem && owned_ext {
            data.remove_file(&file)?;
        }
    }
    Ok(())
}
