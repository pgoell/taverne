//! A character's expression sprites: the pictures SillyTavern's `expressions`
//! extension keeps in the character's own folder, `characters/<card>/`, read
//! and written as its `src/endpoints/sprites.js` leaves them
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/sprites.js>).

use std::fs;
use std::io::{self, Cursor, Read};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use image::ImageFormat;
use zip::ZipArchive;

use super::super::data_dir::{DataDir, DataDirError, Kind};

/// The largest sprite an upload or one picture of a sprite pack may be.
pub const LARGEST_SPRITE: usize = 16 * 1024 * 1024;

/// The largest sprite pack an upload may be. A zip is read whole in memory,
/// where SillyTavern reads it from the file it saved first.
pub const LARGEST_UPLOAD: usize = 64 * 1024 * 1024;

/// The most every picture of one sprite pack may unpack to together, so that
/// a small zip of many large pictures cannot fill the data folder.
const LARGEST_PACK: u64 = 256 * 1024 * 1024;

/// The folder a macOS zip keeps its resource forks in, which holds a copy of
/// every picture under the same name.
const MAC_FORK: &str = "__MACOSX";

/// The extension and media type of each picture taverne stores and serves,
/// which are the kinds every browser shows. Anything else, an SVG among
/// them, could carry code a browser would run from taverne's own origin.
const SHOWN: [(&str, &str); 6] = [
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("avif", "image/avif"),
    ("bmp", "image/bmp"),
];

/// Why an operation on a character's sprites turned out wrong.
#[derive(Debug, thiserror::Error)]
pub enum SpriteError {
    #[error("the upload is {size} bytes, past the {limit} a sprite may be")]
    TooLarge { size: usize, limit: usize },
    #[error("the pack's pictures unpack to more than the {limit} bytes a sprite pack may hold")]
    PackTooLarge { limit: u64 },
    #[error("a sprite is a PNG, JPEG, GIF, WebP, AVIF or BMP picture, and this is none of those")]
    NotAPicture,
    #[error("the characters folder holds no {0:?}")]
    NoCard(String),
    #[error("{card:?} has no sprite {name:?}")]
    Missing { card: String, name: String },
    #[error("the upload is no zip: {0}")]
    NotAPack(String),
    #[error("the zip holds no picture")]
    EmptyPack,
    #[error(transparent)]
    Data(#[from] DataDirError),
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
}

/// One sprite file of a character.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Sprite {
    /// The expression it is shown for: the file name, lower case, cut at the
    /// first `-` or `.`, so that `joy.png`, `joy-1.png` and
    /// `joy.expressive.png` all answer for `joy`, as SillyTavern reads them.
    pub label: String,
    /// The file's name without its extension, which names the sprite in a
    /// route and tells one alternate of a label from another.
    pub name: String,
    /// When the file was last written, in milliseconds since the Unix epoch,
    /// so that a reader can tell a replaced sprite from the one it holds.
    pub version: u64,
}

/// A sprite read back: its bytes and the media type they are.
#[derive(Debug)]
pub struct Held {
    pub bytes: Vec<u8>,
    pub mime: &'static str,
}

/// The expression sprites of the characters of a data folder. Every operation
/// leaves the character's folder as SillyTavern leaves it, so both show the
/// same sprites, and a name from outside cannot reach a file elsewhere.
#[derive(Clone, Debug)]
pub struct Sprites {
    data: DataDir,
}

impl Sprites {
    pub fn new(data: DataDir) -> Self {
        Self { data }
    }

    /// Every sprite of `card`, sorted by file name. A card that was never
    /// given one has no folder, and so no sprites. A file that is no picture
    /// taverne serves is left out, and so is a hidden one.
    pub fn list(&self, card: &str) -> Result<Vec<Sprite>, SpriteError> {
        Ok(self
            .found(card)?
            .into_iter()
            .map(|(_, sprite)| sprite)
            .collect())
    }

    /// The sprite of `card` named `name`, whatever its extension.
    pub fn read(&self, card: &str, name: &str) -> Result<Held, SpriteError> {
        let path = self
            .files(card, name)?
            .pop()
            .ok_or_else(|| missing(card, name))?;
        let bytes = fs::read(&path).map_err(|source| SpriteError::Io { path, source })?;
        let mime = shown(&bytes).ok_or(SpriteError::NotAPicture)?.1;
        Ok(Held { bytes, mime })
    }

    /// Keeps `bytes` as the sprite `name` of `card`, under the extension the
    /// picture itself calls for. As SillyTavern's upload does, every other
    /// file of that name goes, so one label never ends up with two files of
    /// the same name and different extensions. The new file is written first
    /// and the others go after it, so a write that fails leaves the label the
    /// sprite it had.
    pub fn write(&self, card: &str, name: &str, bytes: &[u8]) -> Result<Sprite, SpriteError> {
        let folder = self.folder(card)?;
        if bytes.len() > LARGEST_SPRITE {
            return Err(SpriteError::TooLarge {
                size: bytes.len(),
                limit: LARGEST_SPRITE,
            });
        }
        let (extension, _) = shown(bytes).ok_or(SpriteError::NotAPicture)?;
        let path = self
            .data
            .file(Kind::Characters, &[card, &format!("{name}.{extension}")])?;
        let file = named(&path, name)?;
        self.data.write(&path, &mut Cursor::new(bytes))?;
        for old in self.files(card, name)? {
            if old.file_name() != path.file_name() {
                self.data.remove_file(&old)?;
            }
        }
        sprite_of(&file, &folder.join(&file)).ok_or(SpriteError::NotAPicture)
    }

    /// Keeps every picture of the zip `pack` as a sprite of `card`, named
    /// after the file it came from, as SillyTavern's `upload-zip` does: a
    /// macOS resource fork is skipped and a sprite of that name is replaced.
    /// A picture in a folder inside the zip is written beside the others,
    /// where SillyTavern writes it under a name with the folder glued on.
    ///
    /// An entry whose bytes are no picture is skipped, whatever its name
    /// says, so one file of another kind does not cost the pack the sprites
    /// that follow it.
    pub fn unpack(&self, card: &str, pack: &[u8]) -> Result<Vec<Sprite>, SpriteError> {
        let mut zip = ZipArchive::new(Cursor::new(pack))
            .map_err(|refused| SpriteError::NotAPack(refused.to_string()))?;
        let mut written = Vec::new();
        let mut unpacked = 0u64;
        for index in 0..zip.len() {
            let file = zip
                .by_index(index)
                .map_err(|refused| SpriteError::NotAPack(refused.to_string()))?;
            let path = file
                .name()
                .map_err(|refused| SpriteError::NotAPack(refused.to_string()))?
                .into_owned();
            let Some(name) = packed(&path) else {
                continue;
            };
            let mut bytes = Vec::new();
            file.take(LARGEST_SPRITE as u64 + 1)
                .read_to_end(&mut bytes)
                .map_err(|refused| SpriteError::NotAPack(refused.to_string()))?;
            if shown(&bytes).is_none() {
                continue;
            }
            unpacked = unpacked.saturating_add(bytes.len() as u64);
            if unpacked > LARGEST_PACK {
                return Err(SpriteError::PackTooLarge {
                    limit: LARGEST_PACK,
                });
            }
            written.push(self.write(card, &name, &bytes)?);
        }
        if written.is_empty() {
            return Err(SpriteError::EmptyPack);
        }
        Ok(written)
    }

    /// Removes the sprite `name` of `card`, whatever its extension.
    pub fn delete(&self, card: &str, name: &str) -> Result<(), SpriteError> {
        let files = self.files(card, name)?;
        if files.is_empty() {
            return Err(missing(card, name));
        }
        for file in files {
            self.data.remove_file(&file)?;
        }
        Ok(())
    }

    /// Every sprite of `card` with the file it is, sorted by file name.
    fn found(&self, card: &str) -> Result<Vec<(String, Sprite)>, SpriteError> {
        let folder = self.folder(card)?;
        Ok(names(&folder)?
            .into_iter()
            .filter_map(|file| {
                let sprite = sprite_of(&file, &folder.join(&file))?;
                Some((file, sprite))
            })
            .collect())
    }

    /// The character's own folder, which also says whether the card is there
    /// at all: a name no card answers to names no sprites either.
    fn folder(&self, card: &str) -> Result<PathBuf, SpriteError> {
        let picture = self
            .data
            .file(Kind::Characters, &[&format!("{card}.png")])?;
        if !picture.is_file() {
            return Err(SpriteError::NoCard(card.to_owned()));
        }
        Ok(self.data.file(Kind::Characters, &[card])?)
    }

    /// Every file of `card` whose name without its extension is `name`, as
    /// SillyTavern's upload and delete find the file they replace.
    fn files(&self, card: &str, name: &str) -> Result<Vec<PathBuf>, SpriteError> {
        let folder = self.folder(card)?;
        let wanted = named(&self.data.file(Kind::Characters, &[card, name])?, name)?;
        Ok(names(&folder)?
            .into_iter()
            .filter(|file| stem_of(file) == Some(wanted.as_str()))
            .map(|file| folder.join(file))
            .collect())
    }
}

fn missing(card: &str, name: &str) -> SpriteError {
    SpriteError::Missing {
        card: card.to_owned(),
        name: name.to_owned(),
    }
}

/// The file name `path` ends in, which [`DataDir::file`] has made safe.
fn named(path: &Path, name: &str) -> Result<String, SpriteError> {
    path.file_name()
        .map(|safe| safe.to_string_lossy().into_owned())
        .ok_or_else(|| DataDirError::Name(name.to_owned()).into())
}

/// The sprite the file `name` at `path` is, or none for a file no browser
/// would show as a picture.
fn sprite_of(name: &str, path: &Path) -> Option<Sprite> {
    let stem = stem_of(name)?;
    Some(Sprite {
        label: label_of(stem),
        name: stem.to_owned(),
        version: written(path),
    })
}

/// The sprite name of the file `name`: its name without the extension, or
/// none for a hidden file or one no browser would show as a picture.
fn stem_of(name: &str) -> Option<&str> {
    if name.starts_with('.') {
        return None;
    }
    let extension = Path::new(name).extension()?.to_str()?.to_ascii_lowercase();
    if !SHOWN.iter().any(|(known, _)| *known == extension) {
        return None;
    }
    Path::new(name).file_stem()?.to_str()
}

/// The names of the files in `folder`, sorted, or none when there is no
/// such folder.
fn names(folder: &Path) -> Result<Vec<String>, SpriteError> {
    let read = match fs::read_dir(folder) {
        Ok(read) => read,
        Err(failed) if failed.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => {
            return Err(SpriteError::Io {
                path: folder.to_path_buf(),
                source,
            });
        }
    };
    let mut found = Vec::new();
    for entry in read {
        let entry = entry.map_err(|source| SpriteError::Io {
            path: folder.to_path_buf(),
            source,
        })?;
        found.push(entry.file_name().to_string_lossy().into_owned());
    }
    found.sort();
    Ok(found)
}

/// When the file at `path` was last written, in milliseconds since the Unix
/// epoch, or zero where the file system does not say.
fn written(path: &Path) -> u64 {
    fs::metadata(path)
        .and_then(|found| found.modified())
        .ok()
        .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}

/// The label of the file name `stem`, as SillyTavern's `/get` reads it: lower
/// case, cut at the first `-` or `.` that is not the first character, so that
/// `joy-1` and `joy.expressive` both answer for `joy`.
pub fn label_of(stem: &str) -> String {
    let lower = stem.to_lowercase();
    let cut = lower
        .char_indices()
        .skip(1)
        .find(|(_, letter)| *letter == '-' || *letter == '.')
        .map(|(at, _)| at);
    match cut {
        Some(at) => lower[..at].to_owned(),
        None => lower,
    }
}

/// The name of the sprite the zip entry at `path` holds, or none for anything
/// but a picture: a folder, a resource fork, or a file of another kind.
fn packed(path: &str) -> Option<String> {
    let path = path.replace('\\', "/");
    if path.split('/').any(|part| part == MAC_FORK) {
        return None;
    }
    let name = path.rsplit('/').next()?;
    sprite_of(name, Path::new(name)).map(|sprite| sprite.name)
}

/// The extension and media type `bytes` call for, read from the bytes
/// themselves, so that a picture of another kind than its name says is stored
/// and served as what it is.
fn shown(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    let found = match image::guess_format(bytes).ok()? {
        ImageFormat::Png => "png",
        ImageFormat::Jpeg => "jpg",
        ImageFormat::Gif => "gif",
        ImageFormat::WebP => "webp",
        ImageFormat::Avif => "avif",
        ImageFormat::Bmp => "bmp",
        _ => return None,
    };
    SHOWN.iter().copied().find(|(known, _)| *known == found)
}
