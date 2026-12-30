use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::format::picture::{self, Shape};
use crate::store::data_dir::{DataDir, DataDirError, Kind};

const PORTRAITS: &str = "portrait-top";
const LEGACY_PORTRAITS: &str = "portrait";

/// A folder of pictures, each with its thumbnails in a folder of its own, as
/// SillyTavern's `src/endpoints/thumbnails.js` pairs them
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/thumbnails.js#L32>).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Album {
    /// `backgrounds`, the pictures behind a chat.
    Backgrounds,
    /// `characters`, the PNG cards. Their writes go through
    /// [`crate::store::characters::Characters`], which keeps the card in them.
    Characters,
    /// `User Avatars`, the personas' pictures.
    Personas,
}

impl Album {
    fn folder(self) -> Kind {
        match self {
            Self::Backgrounds => Kind::Backgrounds,
            Self::Characters => Kind::Characters,
            Self::Personas => Kind::UserAvatars,
        }
    }

    fn thumbnails(self) -> Kind {
        match self {
            Self::Backgrounds => Kind::ThumbnailsBg,
            Self::Characters => Kind::ThumbnailsAvatar,
            Self::Personas => Kind::ThumbnailsPersona,
        }
    }

    fn shape(self) -> Shape {
        match self {
            Self::Backgrounds => Shape::Wide,
            Self::Characters | Self::Personas => Shape::Portrait,
        }
    }
}

/// Which copy of a picture to hand out.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Size {
    /// The file itself.
    Whole,
    /// SillyTavern's small thumbnail (see [`Pictures::thumbnail`]).
    Thumbnail,
    /// A 512 by 768 JPEG for a portrait shown large, kept in `thumbnails/portrait-top`
    /// beside SillyTavern's thumbnails. A background has none and answers its
    /// thumbnail.
    Portrait,
}

/// Why an operation on an album turned out wrong.
#[derive(Debug, thiserror::Error)]
pub enum AlbumError {
    #[error(transparent)]
    Data(#[from] DataDirError),
    #[error("no picture {0:?}")]
    Missing(String),
    #[error("a picture is already named {0:?}")]
    Taken(String),
    #[error("{0:?} names no picture: the name ends in no picture's extension, such as .png")]
    NotPicture(String),
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
}

/// A picture's bytes and their media type.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Picture {
    pub bytes: Vec<u8>,
    pub media_type: &'static str,
}

/// The albums of a data folder, read and written as SillyTavern's
/// `backgrounds.js`, `avatars.js` and `thumbnails.js` leave them, so both can
/// work on one folder and share one thumbnail cache.
#[derive(Clone, Debug)]
pub struct Pictures {
    data: DataDir,
}

impl Pictures {
    pub fn new(data: DataDir) -> Self {
        Self { data }
    }

    /// The file names of the album's pictures, sorted, as SillyTavern's
    /// `getImages` lists them: files whose extension is a picture's.
    pub fn list(&self, album: Album) -> Result<Vec<String>, AlbumError> {
        let folder = self.data.path(album.folder());
        let read = match fs::read_dir(&folder) {
            Err(source) if source.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            read => read.map_err(|source| io_error(&folder, source))?,
        };
        let mut names = Vec::new();
        for entry in read {
            let entry = entry.map_err(|source| io_error(&folder, source))?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if entry.path().is_file() && picture::media_type(&name).is_some() {
                names.push(name);
            }
        }
        names.sort_by_cached_key(|name| name.to_lowercase());
        Ok(names)
    }

    /// The picture `name` of the album.
    pub fn read(&self, album: Album, name: &str) -> Result<Picture, AlbumError> {
        let media_type = picture::media_type(name).ok_or_else(|| missing(name))?;
        let path = self.data.file(album.folder(), &[name])?;
        Ok(Picture {
            bytes: read_file(&path, name)?,
            media_type,
        })
    }

    /// Writes `bytes` as the picture `name`, over one of that name, and drops
    /// its thumbnail. Answers the file name it went in under, which is `name`
    /// as SillyTavern's `sanitize-filename` leaves it.
    pub fn write(&self, album: Album, name: &str, bytes: &[u8]) -> Result<String, AlbumError> {
        let path = self.named(album, name)?;
        self.data.write(&path, &mut &bytes[..])?;
        let stored = file_name(&path);
        self.forget_thumbnail(album, &stored)?;
        Ok(stored)
    }

    /// Moves the picture `from` to `to`, refusing a name another picture has,
    /// and drops the old name's thumbnail, as SillyTavern's background rename
    /// does. Answers the file name it went in under.
    pub fn rename(&self, album: Album, from: &str, to: &str) -> Result<String, AlbumError> {
        let old = self.data.file(album.folder(), &[from])?;
        if !old.is_file() {
            return Err(missing(from));
        }
        let new = self.named(album, to)?;
        let stored = file_name(&new);
        if new.exists() {
            return Err(AlbumError::Taken(stored));
        }
        self.data.rename(&old, &new)?;
        self.forget_thumbnail(album, from)?;
        Ok(stored)
    }

    /// Removes the picture `name` and its thumbnail.
    pub fn delete(&self, album: Album, name: &str) -> Result<(), AlbumError> {
        let path = self.data.file(album.folder(), &[name])?;
        self.data.remove_file(&path).map_err(|error| {
            if error.is_not_found() {
                missing(name)
            } else {
                error.into()
            }
        })?;
        self.forget_thumbnail(album, name)
    }

    /// The copy of the picture `name` that `size` names.
    pub fn sized(&self, album: Album, name: &str, size: Size) -> Result<Picture, AlbumError> {
        match (size, album) {
            (Size::Whole, _) => self.read(album, name),
            (Size::Thumbnail, _) | (Size::Portrait, Album::Backgrounds) => {
                self.thumbnail(album, name)
            }
            (Size::Portrait, Album::Characters | Album::Personas) => {
                let kept = self.portrait_of(album, name)?;
                self.kept(album, name, &kept, Shape::Card)
            }
        }
    }

    /// What names this state of the picture `name`, its length and when it
    /// last changed, read without reading the picture: two reads that answer
    /// the same are of the same bytes, and of the same copies of them.
    pub fn version(&self, album: Album, name: &str) -> Result<String, AlbumError> {
        let path = self.data.file(album.folder(), &[name])?;
        let found = fs::metadata(&path).map_err(|source| match source.kind() {
            io::ErrorKind::NotFound => missing(name),
            _ => io_error(&path, source),
        })?;
        let changed = found
            .modified()
            .map_err(|source| io_error(&path, source))?
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default();
        Ok(format!("top-{:x}-{:x}", found.len(), changed.as_nanos()))
    }

    /// The thumbnail of the picture `name`, kept in the album's thumbnail
    /// folder under the picture's own file name, as SillyTavern's
    /// `generateThumbnail` keeps it. A kept thumbnail is handed out until the
    /// picture changes after it was written. A GIF, or a picture taverne
    /// cannot read, is handed out whole, as SillyTavern serves the original
    /// when it makes no thumbnail.
    pub fn thumbnail(&self, album: Album, name: &str) -> Result<Picture, AlbumError> {
        let kept = self.data.file(album.thumbnails(), &[name])?;
        self.kept(album, name, &kept, album.shape())
    }

    fn kept(
        &self,
        album: Album,
        name: &str,
        kept: &Path,
        shape: Shape,
    ) -> Result<Picture, AlbumError> {
        let source = self.data.file(album.folder(), &[name])?;
        let changed = changed(&source, name)?;
        if let Some(bytes) = fresh(kept, changed) {
            let media_type = picture::thumbnail_type(&bytes);
            return Ok(Picture { bytes, media_type });
        }
        let whole = self.read(album, name)?;
        if whole.media_type == "image/gif" {
            return Ok(whole);
        }
        let Ok(bytes) = picture::thumbnail(&whole.bytes, shape) else {
            return Ok(whole);
        };
        self.data.write_cache(kept, &mut &bytes[..])?;
        Ok(Picture {
            bytes,
            media_type: "image/jpeg",
        })
    }

    /// Removes the kept thumbnail and portrait of the picture `name`, as SillyTavern's
    /// `invalidateThumbnail` does, so a picture that takes the name later
    /// starts without it.
    pub fn forget_thumbnail(&self, album: Album, name: &str) -> Result<(), AlbumError> {
        let thumbnail = self.data.file(album.thumbnails(), &[name])?;
        let portrait = self.portrait_of(album, name)?;
        let legacy = self.data.file(
            Kind::Thumbnails,
            &[LEGACY_PORTRAITS, album.folder().folder(), name],
        )?;
        for kept in [thumbnail, portrait, legacy] {
            if let Err(error) = self.data.remove_file(&kept)
                && !error.is_not_found()
            {
                return Err(error.into());
            }
        }
        Ok(())
    }

    fn portrait_of(&self, album: Album, name: &str) -> Result<PathBuf, AlbumError> {
        Ok(self.data.file(
            Kind::Thumbnails,
            &[PORTRAITS, album.folder().folder(), name],
        )?)
    }

    fn named(&self, album: Album, name: &str) -> Result<PathBuf, AlbumError> {
        let path = self.data.file(album.folder(), &[name])?;
        if picture::media_type(&file_name(&path)).is_none() {
            return Err(AlbumError::NotPicture(name.to_owned()));
        }
        Ok(path)
    }
}

fn changed(path: &Path, name: &str) -> Result<SystemTime, AlbumError> {
    fs::metadata(path)
        .and_then(|found| found.modified())
        .map_err(|source| match source.kind() {
            io::ErrorKind::NotFound => missing(name),
            _ => io_error(path, source),
        })
}

/// The kept thumbnail, unless it is missing or older than the picture.
fn fresh(kept: &Path, changed: SystemTime) -> Option<Vec<u8>> {
    let written = fs::metadata(kept).and_then(|found| found.modified()).ok()?;
    if written < changed {
        return None;
    }
    fs::read(kept).ok()
}

fn read_file(path: &Path, name: &str) -> Result<Vec<u8>, AlbumError> {
    fs::read(path).map_err(|source| match source.kind() {
        io::ErrorKind::NotFound => missing(name),
        _ => io_error(path, source),
    })
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn missing(name: &str) -> AlbumError {
    AlbumError::Missing(name.to_owned())
}

fn io_error(path: &Path, source: io::Error) -> AlbumError {
    AlbumError::Io {
        path: path.to_path_buf(),
        source,
    }
}
