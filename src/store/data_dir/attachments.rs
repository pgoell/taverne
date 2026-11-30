use std::fs;
use std::io;
use std::path::PathBuf;

use crate::format::chat::{File, Media, MediaKind};
use crate::store::data_dir::{DataDir, DataDirError, Kind, safe_name};

/// The largest picture, video or sound an upload may be.
pub const LARGEST_MEDIA: usize = 32 * 1024 * 1024;

/// The largest file an upload may be. A file goes into the prompt whole, so
/// one past this would not fit any model's context.
pub const LARGEST_FILE: usize = 4 * 1024 * 1024;

const IMAGES: &str = "images";
const FILES: &str = "files";
const TEXT: &str = "text/plain; charset=utf-8";

/// Why an upload or a lookup was turned down.
#[derive(Debug, thiserror::Error)]
pub enum AttachmentError {
    #[error("the upload is {size} bytes, past the {limit} an attachment may be")]
    TooLarge { size: usize, limit: usize },
    #[error("the upload is no picture, video or sound taverne knows")]
    NotMedia,
    #[error("the upload is no UTF-8 text")]
    NotText,
    #[error("{0:?} names no attachment")]
    Url(String),
    #[error("no attachment at {0:?}")]
    Missing(String),
    #[error(transparent)]
    Data(#[from] DataDirError),
}

/// A stored attachment, read back.
#[derive(Debug)]
pub struct Stored {
    pub bytes: Vec<u8>,
    /// Its media type, from its first bytes. Anything that is no picture,
    /// video or sound is plain text, so that a browser never runs it.
    pub mime: &'static str,
}

/// The files messages carry: pictures, videos and sounds under
/// `user/images/<folder>`, other files under `user/files`, where SillyTavern
/// keeps them. Each is named by its URL, `/user/images/<folder>/<file>` or
/// `/user/files/<file>`, and a URL that would name anything else, a `..` or a
/// hidden file among them, names nothing.
#[derive(Clone, Debug)]
pub struct Attachments {
    data: DataDir,
}

impl Attachments {
    pub fn new(data: DataDir) -> Self {
        Self { data }
    }

    /// Keeps `bytes` as a picture, video or sound in `folder`, named for the
    /// moment `now`, in milliseconds since the Unix epoch. The kind and the
    /// extension come from the bytes themselves, so a file of any other kind
    /// is turned down whatever its name says.
    pub fn add_media(
        &self,
        folder: &str,
        bytes: &[u8],
        now: i64,
    ) -> Result<Media, AttachmentError> {
        limit(bytes, LARGEST_MEDIA)?;
        let folder = strict(folder).ok_or_else(|| AttachmentError::Url(folder.to_owned()))?;
        let (kind, extension) = sniff(bytes).ok_or(AttachmentError::NotMedia)?;
        let name = self.write(&[IMAGES, folder], &now.to_string(), extension, bytes)?;
        Ok(Media {
            url: format!("/user/{IMAGES}/{folder}/{name}"),
            kind,
        })
    }

    /// Keeps `bytes`, which must be UTF-8 text, as a file the user named
    /// `name`. It is stored under a name of its own, the moment and the
    /// letters of `name` that are safe in any file system.
    pub fn add_file(&self, name: &str, bytes: &[u8], now: i64) -> Result<File, AttachmentError> {
        limit(bytes, LARGEST_FILE)?;
        std::str::from_utf8(bytes).map_err(|_| AttachmentError::NotText)?;
        let (stem, extension) = slug(name);
        let stored = self.write(&[FILES], &format!("{now}_{stem}"), &extension, bytes)?;
        Ok(File {
            url: format!("/user/{FILES}/{stored}"),
            name: name.to_owned(),
            size: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
            created: now,
            text: None,
        })
    }

    /// The attachment at `url`.
    pub fn read(&self, url: &str) -> Result<Stored, AttachmentError> {
        let path = self.locate(url)?;
        let bytes = fs::read(&path).map_err(|source| match source.kind() {
            io::ErrorKind::NotFound => AttachmentError::Missing(url.to_owned()),
            _ => AttachmentError::Data(DataDirError::Io { path, source }),
        })?;
        Ok(Stored {
            mime: sniff(&bytes).map_or(TEXT, |(_, extension)| mime(extension)),
            bytes,
        })
    }

    /// The text of the file at `url`, for the prompt.
    pub fn text(&self, url: &str) -> Result<String, AttachmentError> {
        let stored = self.read(url)?;
        limit(&stored.bytes, LARGEST_FILE)?;
        String::from_utf8(stored.bytes).map_err(|_| AttachmentError::NotText)
    }

    /// Whether an attachment is kept at `url`.
    pub fn exists(&self, url: &str) -> bool {
        self.locate(url).is_ok_and(|path| path.is_file())
    }

    /// The pictures of the gallery folder `name`, as the URLs
    /// `/user/images/<name>/<file>`, sorted by file name. A folder nothing
    /// was ever put in holds none.
    pub fn gallery(&self, name: &str) -> Result<Vec<String>, AttachmentError> {
        let folder = strict(name).ok_or_else(|| AttachmentError::Url(name.to_owned()))?;
        let path = self.data.file(Kind::User, &[IMAGES, folder])?;
        let Ok(held) = fs::read_dir(&path) else {
            return Ok(Vec::new());
        };
        let mut found: Vec<String> = held
            .filter_map(Result::ok)
            .filter(|entry| entry.path().is_file())
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|file| strict(file).is_some())
            .map(|file| format!("/user/{IMAGES}/{folder}/{file}"))
            .collect();
        found.sort();
        Ok(found)
    }

    /// Deletes the attachment at `url`.
    pub fn delete(&self, url: &str) -> Result<(), AttachmentError> {
        let path = self.locate(url)?;
        fs::remove_file(&path).map_err(|source| match source.kind() {
            io::ErrorKind::NotFound => AttachmentError::Missing(url.to_owned()),
            _ => AttachmentError::Data(DataDirError::Io { path, source }),
        })
    }

    /// The path `url` names: `user/images/<folder>/<file>` or
    /// `user/files/<file>`, a leading `/` or none, each name one a file system
    /// keeps as it is and none of them hidden.
    fn locate(&self, url: &str) -> Result<PathBuf, AttachmentError> {
        let wrong = || AttachmentError::Url(url.to_owned());
        let decoded = decode(url.strip_prefix('/').unwrap_or(url)).ok_or_else(wrong)?;
        let parts: Vec<&str> = decoded.split('/').collect();
        let names = match parts.as_slice() {
            ["user", IMAGES, folder, name] => vec![IMAGES, *folder, *name],
            ["user", FILES, name] => vec![FILES, *name],
            _ => return Err(wrong()),
        };
        if names.iter().any(|name| strict(name).is_none()) {
            return Err(wrong());
        }
        Ok(self.data.file(Kind::User, &names)?)
    }

    /// Writes `bytes` to `<stem>.<extension>` under `folders`, or under
    /// `<stem>-<n>.<extension>` for the first `n` that names no file yet, and
    /// answers the name it took.
    fn write(
        &self,
        folders: &[&str],
        stem: &str,
        extension: &str,
        mut bytes: &[u8],
    ) -> Result<String, AttachmentError> {
        let mut turn = 0;
        loop {
            let name = if turn == 0 {
                format!("{stem}.{extension}")
            } else {
                format!("{stem}-{turn}.{extension}")
            };
            let mut names = folders.to_vec();
            names.push(&name);
            let path = self.data.file(Kind::User, &names)?;
            if !path.exists() {
                self.data.write(&path, &mut bytes)?;
                return Ok(name);
            }
            turn += 1;
        }
    }
}

fn limit(bytes: &[u8], limit: usize) -> Result<(), AttachmentError> {
    if bytes.len() > limit {
        return Err(AttachmentError::TooLarge {
            size: bytes.len(),
            limit,
        });
    }
    Ok(())
}

/// `name` when a file system keeps it as it is and it is not hidden.
fn strict(name: &str) -> Option<&str> {
    (safe_name(name).as_deref() == Some(name) && !name.starts_with('.')).then_some(name)
}

/// The stem and extension a file named `name` is stored under: ASCII letters,
/// digits, `-` and `_` kept and every other character made `_`, as
/// SillyTavern's `validateAssetFileName` in `src/endpoints/files.js` allows,
/// the stem cut to 64 bytes. A name without an extension is stored as `.txt`.
fn slug(name: &str) -> (String, String) {
    let safe = |part: &str, most: usize| -> String {
        part.chars()
            .map(|letter| {
                if letter.is_ascii_alphanumeric() || letter == '-' || letter == '_' {
                    letter
                } else {
                    '_'
                }
            })
            .take(most)
            .collect()
    };
    let (stem, extension) = name
        .rsplit_once('.')
        .filter(|(stem, extension)| !stem.is_empty() && !extension.is_empty())
        .unwrap_or((name, "txt"));
    let stem = safe(stem, 64);
    (
        if stem.is_empty() {
            "file".to_owned()
        } else {
            stem
        },
        safe(extension, 16).to_ascii_lowercase(),
    )
}

/// `text` with each `%XX` decoded, or `None` when one is not a byte or the
/// bytes are not UTF-8.
fn decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        if byte == b'%' {
            let hex = std::str::from_utf8(bytes.get(at + 1..at + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            at += 3;
        } else {
            out.push(byte);
            at += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// What the first bytes of a file say it is, and the extension it is kept
/// under. The signatures are the ones the WHATWG MIME Sniffing standard
/// matches (<https://mimesniff.spec.whatwg.org/#matching-an-image-type-pattern>).
///
/// Every file taverne writes for bytes it was handed is named by this, so
/// that a reader going by the extension is told what the bytes really are.
/// [`Attachments::add_media`] is one caller; a drawn background, which goes
/// to the backgrounds album rather than here, is another.
pub(crate) fn sniff(bytes: &[u8]) -> Option<(MediaKind, &'static str)> {
    let at =
        |offset: usize, signature: &[u8]| bytes.get(offset..)?.starts_with(signature).then_some(());
    let found = [
        (at(0, b"\x89PNG\r\n\x1a\n"), MediaKind::Image, "png"),
        (at(0, b"\xff\xd8\xff"), MediaKind::Image, "jpg"),
        (
            at(0, b"GIF87a").or_else(|| at(0, b"GIF89a")),
            MediaKind::Image,
            "gif",
        ),
        (
            at(0, b"RIFF").and(at(8, b"WEBPVP")),
            MediaKind::Image,
            "webp",
        ),
        (at(0, b"BM"), MediaKind::Image, "bmp"),
        (at(0, b"RIFF").and(at(8, b"WAVE")), MediaKind::Audio, "wav"),
        (at(0, b"OggS\0"), MediaKind::Audio, "ogg"),
        (at(0, b"fLaC"), MediaKind::Audio, "flac"),
        (at(0, b"ID3"), MediaKind::Audio, "mp3"),
        (at(4, b"ftyp"), MediaKind::Video, "mp4"),
        (at(0, b"\x1a\x45\xdf\xa3"), MediaKind::Video, "webm"),
    ];
    found
        .into_iter()
        .find_map(|(matched, kind, extension)| matched.map(|()| (kind, extension)))
}

/// The media type an extension [`sniff`] gave stands for.
fn mime(extension: &str) -> &'static str {
    match extension {
        "png" => "image/png",
        "jpg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "flac" => "audio/flac",
        "mp3" => "audio/mpeg",
        "mp4" => "video/mp4",
        _ => "video/webm",
    }
}
