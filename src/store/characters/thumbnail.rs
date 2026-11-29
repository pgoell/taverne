use std::fs;
use std::io::{self, Cursor};
use std::path::Path;
use std::time::SystemTime;

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;

use super::{CharacterError, Characters, read_file};
use crate::store::data_dir::Kind;

/// SillyTavern's default avatar thumbnail size, width by height, and JPEG
/// quality, `thumbnails.dimensions.avatar` and `thumbnails.quality` of its
/// `default/config.yaml`
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/default/config.yaml#L232>).
const WIDTH: u32 = 96;
const HEIGHT: u32 = 144;
const QUALITY: u8 = 95;

impl Characters {
    /// The thumbnail of `<stem>.png`, kept in `thumbnails/avatar` under the
    /// card's own file name, as SillyTavern's `generateThumbnail` keeps it
    /// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/thumbnails.js#L100>):
    /// the picture cropped to fill 96 by 144 and written as a JPEG. A kept
    /// thumbnail is handed out until the card changes after it was written,
    /// so SillyTavern and taverne share one cache. A thumbnail SillyTavern
    /// wrote as a PNG, by its `thumbnails.format` setting, is handed out as
    /// that PNG.
    pub fn thumbnail(&self, stem: &str) -> Result<Vec<u8>, CharacterError> {
        let source = self.picture(stem)?;
        let changed = changed(&source, stem)?;
        let named = format!("{stem}.png");
        let kept = self.data.file(Kind::ThumbnailsAvatar, &[named.as_str()])?;
        if let Some(thumbnail) = fresh(&kept, changed) {
            return Ok(thumbnail);
        }
        let png = read_file(&source, stem)?;
        let thumbnail = shrink(&png).map_err(|source| CharacterError::Thumbnail {
            path: kept.clone(),
            source,
        })?;
        self.data.write(&kept, &mut &thumbnail[..])?;
        Ok(thumbnail)
    }

    /// Removes the kept thumbnail of `<stem>.png`, as SillyTavern's
    /// `invalidateThumbnail` does when a card goes or moves, so a card that
    /// takes the name later starts without it.
    pub(super) fn forget_thumbnail(&self, stem: &str) -> Result<(), CharacterError> {
        let named = format!("{stem}.png");
        let kept = self.data.file(Kind::ThumbnailsAvatar, &[named.as_str()])?;
        match fs::remove_file(&kept) {
            Err(source) if source.kind() != io::ErrorKind::NotFound => {
                Err(CharacterError::Io { path: kept, source })
            }
            _ => Ok(()),
        }
    }
}

fn changed(path: &Path, stem: &str) -> Result<SystemTime, CharacterError> {
    fs::metadata(path)
        .and_then(|found| found.modified())
        .map_err(|source| match source.kind() {
            io::ErrorKind::NotFound => CharacterError::Missing(stem.to_owned()),
            _ => CharacterError::Io {
                path: path.to_path_buf(),
                source,
            },
        })
}

/// The kept thumbnail, unless it is missing or older than the card.
fn fresh(kept: &Path, changed: SystemTime) -> Option<Vec<u8>> {
    let written = fs::metadata(kept).and_then(|found| found.modified()).ok()?;
    if written < changed {
        return None;
    }
    fs::read(kept).ok()
}

fn shrink(png: &[u8]) -> Result<Vec<u8>, image::ImageError> {
    let picture = image::load_from_memory(png)?;
    let small = picture
        .resize_to_fill(WIDTH, HEIGHT, FilterType::Triangle)
        .to_rgb8();
    let mut out = Cursor::new(Vec::new());
    JpegEncoder::new_with_quality(&mut out, QUALITY).encode_image(&small)?;
    Ok(out.into_inner())
}
