use std::borrow::Cow;
use std::io::Cursor;
use std::path::Path;

use image::codecs::jpeg::JpegEncoder;
use image::error::{LimitError, LimitErrorKind};
use image::imageops::FilterType;
use image::{DynamicImage, ImageError, ImageFormat, ImageReader, Limits};

/// The size SillyTavern resizes a cropped card picture to when the crop asks
/// for it, `AVATAR_WIDTH` and `AVATAR_HEIGHT` of its `src/constants.js`
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/constants.js#L358>).
pub const CARD_WIDTH: u32 = 512;
pub const CARD_HEIGHT: u32 = 768;

/// SillyTavern's default thumbnail sizes, width by height, and JPEG quality,
/// `thumbnails.dimensions` and `thumbnails.quality` of its
/// `default/config.yaml`
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/default/config.yaml#L232>).
const PORTRAIT: (u32, u32) = (96, 144);
const WIDE: (u32, u32) = (160, 90);
const QUALITY: u8 = 95;

/// The size and JPEG quality of a portrait, the picture the gallery and the
/// chat show in place of the whole card: a card's own 512 by 768, so it loses
/// no pixel, at a quality that keeps it near a fortieth of the PNG.
const CARD: (u32, u32) = (CARD_WIDTH, CARD_HEIGHT);
const PORTRAIT_QUALITY: u8 = 85;

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// Maximum image width or height accepted when decoding or cropping.
pub const MAX_IMAGE_DIMENSION: u32 = 16_384;

/// Maximum pixel count accepted when decoding an image.
const MAX_IMAGE_PIXELS: u64 = 64 * 1024 * 1024;

/// A 16-bit RGBA pixel needs eight bytes.
const MAX_IMAGE_ALLOC: u64 = MAX_IMAGE_PIXELS * 8;

/// Why a picture could not be made into another.
#[derive(Debug, thiserror::Error)]
pub enum PictureError {
    #[error("not a picture taverne can read: {0}")]
    Unreadable(#[from] ImageError),
    #[error("the crop holds no pixel")]
    EmptyCrop,
    #[error("the crop lies outside the picture")]
    CropOutOfBounds,
    #[error("the picture dimensions exceed the allowed limit")]
    TooLarge,
}

/// The part of a picture to keep, in pixels from its top left, as
/// SillyTavern's cropper sends it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Crop {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    /// Resizes the kept part to [`CARD_WIDTH`] by [`CARD_HEIGHT`].
    pub resize: bool,
}

/// How a thumbnail is cut.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Shape {
    /// Cropped to fill 96 by 144, for characters and personas.
    Portrait,
    /// Cropped to fill 512 by 768 at a lower quality, for a portrait shown
    /// large. SillyTavern has no such size.
    Card,
    /// Scaled to hold as many pixels as 160 by 90, in the picture's own
    /// proportions, for backgrounds.
    Wide,
}

/// `picture` as the PNG SillyTavern's `applyAvatarCropResize` stores
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/characters.js#L283>):
/// with a crop, the kept part, stretched to fill the crop's size or
/// [`CARD_WIDTH`] by [`CARD_HEIGHT`] when it asks to be resized; without one,
/// the picture itself, a PNG handed back untouched and any other format
/// converted.
pub fn as_png(picture: &[u8], crop: Option<Crop>) -> Result<Cow<'_, [u8]>, PictureError> {
    let Some(crop) = crop else {
        if picture.starts_with(PNG_SIGNATURE) {
            validate_png(picture)?;
            return Ok(Cow::Borrowed(picture));
        }
        return Ok(Cow::Owned(png(&decode_bounded(picture, None)?)?));
    };
    if crop.width == 0 || crop.height == 0 {
        return Err(PictureError::EmptyCrop);
    }
    let read = decode_bounded(picture, None)?;
    let end_x = u64::from(crop.x) + u64::from(crop.width);
    let end_y = u64::from(crop.y) + u64::from(crop.height);
    if end_x > u64::from(read.width()) || end_y > u64::from(read.height()) {
        return Err(PictureError::CropOutOfBounds);
    }
    let kept = read.crop_imm(crop.x, crop.y, crop.width, crop.height);
    let out = if crop.resize {
        fill_center(&kept, CARD_WIDTH, CARD_HEIGHT)
    } else {
        kept
    };
    Ok(Cow::Owned(png(&out)?))
}

/// Verifies that `bytes` decodes as a valid PNG within [`MAX_IMAGE_DIMENSION`]
/// and [`MAX_IMAGE_PIXELS`].
pub(crate) fn validate_png(bytes: &[u8]) -> Result<(), PictureError> {
    let _decoded = decode_bounded(bytes, Some(ImageFormat::Png))?;
    Ok(())
}

fn decode_bounded(bytes: &[u8], format: Option<ImageFormat>) -> Result<DynamicImage, PictureError> {
    check_dimensions(bytes, format)?;
    Ok(reader_for(bytes, format)?.decode()?)
}

pub(crate) fn check_dimensions(
    bytes: &[u8],
    format: Option<ImageFormat>,
) -> Result<(), PictureError> {
    let (width, height) = reader_for(bytes, format)?.into_dimensions()?;
    if width == 0
        || height == 0
        || width > MAX_IMAGE_DIMENSION
        || height > MAX_IMAGE_DIMENSION
        || u64::from(width) * u64::from(height) > MAX_IMAGE_PIXELS
    {
        return Err(PictureError::TooLarge);
    }
    Ok(())
}

fn decode_limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_DIMENSION);
    limits.max_image_height = Some(MAX_IMAGE_DIMENSION);
    limits.max_alloc = Some(MAX_IMAGE_ALLOC);
    limits
}

fn reader_for(
    bytes: &[u8],
    format: Option<ImageFormat>,
) -> Result<ImageReader<Cursor<&[u8]>>, ImageError> {
    let mut reader = match format {
        Some(known) => ImageReader::with_format(Cursor::new(bytes), known),
        None => ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .map_err(ImageError::IoError)?,
    };
    reader.limits(decode_limits());
    Ok(reader)
}

/// The JPEG thumbnail of `picture`, as SillyTavern's `processSingleImage`
/// cuts it
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/thumbnails.js#L196>),
/// anchored to the top edge for tall portraits so faces stay in frame.
pub fn thumbnail(picture: &[u8], shape: Shape) -> Result<Vec<u8>, ImageError> {
    let read = decode_bounded(picture, None).map_err(|error| match error {
        PictureError::Unreadable(inner) => inner,
        _ => ImageError::Limits(LimitError::from_kind(LimitErrorKind::DimensionError)),
    })?;
    let (small, quality) = match shape {
        Shape::Portrait => (fill_top(&read, PORTRAIT.0, PORTRAIT.1), QUALITY),
        Shape::Card => (fill_top(&read, CARD.0, CARD.1), PORTRAIT_QUALITY),
        Shape::Wide => {
            let (width, height) = same_area(read.width(), read.height());
            (
                read.resize_exact(width, height, FilterType::Triangle),
                QUALITY,
            )
        }
    };
    let mut out = Cursor::new(Vec::new());
    JpegEncoder::new_with_quality(&mut out, quality).encode_image(&small.to_rgb8())?;
    Ok(out.into_inner())
}

fn fill_center(picture: &DynamicImage, width: u32, height: u32) -> DynamicImage {
    let (x, y, crop_w, crop_h) =
        aspect_crop(picture.width(), picture.height(), width, height, true);
    picture
        .crop_imm(x, y, crop_w, crop_h)
        .resize_exact(width, height, FilterType::Triangle)
}

fn fill_top(picture: &DynamicImage, width: u32, height: u32) -> DynamicImage {
    let (x, y, crop_w, crop_h) =
        aspect_crop(picture.width(), picture.height(), width, height, false);
    picture
        .crop_imm(x, y, crop_w, crop_h)
        .resize_exact(width, height, FilterType::Triangle)
}

fn aspect_crop(
    src_w: u32,
    src_h: u32,
    width: u32,
    height: u32,
    center_y: bool,
) -> (u32, u32, u32, u32) {
    let src_w = src_w.max(1);
    let src_h = src_h.max(1);
    if u64::from(src_w) * u64::from(height) > u64::from(width) * u64::from(src_h) {
        let crop_w =
            ((u64::from(src_h) * u64::from(width)) / u64::from(height)).clamp(1, u64::from(src_w));
        let crop_w = u32::try_from(crop_w).unwrap_or(src_w);
        ((src_w - crop_w) / 2, 0, crop_w, src_h)
    } else {
        let crop_h =
            ((u64::from(src_w) * u64::from(height)) / u64::from(width)).clamp(1, u64::from(src_h));
        let crop_h = u32::try_from(crop_h).unwrap_or(src_h);
        let y = if center_y { (src_h - crop_h) / 2 } else { 0 };
        (0, y, src_w, crop_h)
    }
}

/// The media type of a picture file, by its extension as the `mime-types`
/// package SillyTavern lists pictures with reads it, or `None` when the name
/// is not a picture's.
pub fn media_type(name: &str) -> Option<&'static str> {
    let extension = Path::new(name).extension()?.to_str()?.to_ascii_lowercase();
    Some(match extension.as_str() {
        "png" => "image/png",
        "apng" => "image/apng",
        "jpg" | "jpeg" | "jpe" | "jfif" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        "svg" => "image/svg+xml",
        "ico" => "image/vnd.microsoft.icon",
        _ => return None,
    })
}

/// The media type of `bytes`, a thumbnail taverne or SillyTavern wrote: PNG
/// when SillyTavern's `thumbnails.format` asked for it, else JPEG.
pub fn thumbnail_type(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(PNG_SIGNATURE) {
        "image/png"
    } else {
        "image/jpeg"
    }
}

fn png(picture: &DynamicImage) -> Result<Vec<u8>, ImageError> {
    let mut out = Cursor::new(Vec::new());
    picture.write_to(&mut out, ImageFormat::Png)?;
    Ok(out.into_inner())
}

/// The width and height that keep `width` to `height` and hold as many pixels
/// as [`WIDE`], rounded as SillyTavern rounds them, and never below one.
fn same_area(width: u32, height: u32) -> (u32, u32) {
    let area = f64::from(WIDE.0 * WIDE.1);
    let ratio = f64::from(width) / f64::from(height.max(1));
    let side = |length: f64| (length.round() as u32).max(1);
    (side((area * ratio).sqrt()), side((area / ratio).sqrt()))
}

#[cfg(test)]
mod tests {
    use super::{MAX_IMAGE_PIXELS, decode_limits};

    #[test]
    fn decoder_accepts_rgba16_at_the_pixel_limit() {
        let side = 8192;
        assert_eq!(u64::from(side) * u64::from(side), MAX_IMAGE_PIXELS);
        decode_limits()
            .reserve_buffer(side, side, image::ColorType::Rgba16)
            .expect("the largest supported pixel buffer");
    }
}
