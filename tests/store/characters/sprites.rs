use std::io::{Cursor, Write};

use image::{ImageFormat, Rgb, RgbImage};
use taverne::format::card::Card;
use taverne::store::characters::Characters;
use taverne::store::characters::sprites::{SpriteError, Sprites};
use taverne::store::data_dir::{DataDir, Kind};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use crate::{Scratch, names};

const CARD: &str = "Bea";

/// A card to hang sprites on, as SillyTavern's own folder holds one.
fn card(data: DataDir) -> Sprites {
    Characters::new(data.clone())
        .create(
            &Card {
                name: CARD.to_owned(),
                ..Card::default()
            },
            None,
        )
        .expect("the card is written");
    Sprites::new(data)
}

/// A one-pixel picture of `format`, as a user would upload one.
fn picture(format: ImageFormat) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    RgbImage::from_pixel(1, 1, Rgb([9, 9, 9]))
        .write_to(&mut out, format)
        .expect("a picture");
    out.into_inner()
}

/// Writes `files` into the character's own folder, as SillyTavern's sprite
/// upload leaves them.
fn fill(data: &DataDir, files: &[(&str, &[u8])]) {
    for (name, bytes) in files {
        let path = data
            .file(Kind::Characters, &[CARD, name])
            .expect("a sprite path");
        data.write(&path, &mut Cursor::new(bytes))
            .expect("the sprite is written");
    }
}

fn pack(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in files {
        out.start_file(*name, SimpleFileOptions::default())
            .expect("an entry");
        out.write_all(bytes).expect("the entry's bytes");
    }
    out.finish().expect("a finished archive").into_inner()
}

fn labelled(sprites: &Sprites) -> Vec<(String, String)> {
    sprites
        .list(CARD)
        .expect("the sprites")
        .into_iter()
        .map(|sprite| (sprite.label, sprite.name))
        .collect()
}

#[test]
fn lists_a_sillytavern_folder_with_its_alternates() {
    let scratch = Scratch::new("sprites-list");
    let data = scratch.open();
    let sprites = card(data.clone());
    let png = picture(ImageFormat::Png);
    let jpeg = picture(ImageFormat::Jpeg);
    fill(
        &data,
        &[
            ("joy.png", &png),
            ("joy-1.png", &png),
            ("joy.expressive.png", &png),
            ("Anger.jpg", &jpeg),
            ("notes.txt", b"not a picture"),
            (".hidden.png", &png),
        ],
    );

    assert_eq!(
        labelled(&sprites),
        [
            ("anger".to_owned(), "Anger".to_owned()),
            ("joy".to_owned(), "joy-1".to_owned()),
            ("joy".to_owned(), "joy.expressive".to_owned()),
            ("joy".to_owned(), "joy".to_owned()),
        ],
        "a label is the file name cut at the first dash or dot, and only pictures are listed"
    );
}

#[test]
fn a_card_without_sprites_has_none_and_an_unknown_card_is_missing() {
    let scratch = Scratch::new("sprites-empty");
    let data = scratch.open();
    let sprites = card(data);

    assert_eq!(sprites.list(CARD).expect("no sprites"), []);
    assert!(matches!(
        sprites.list("Nobody"),
        Err(SpriteError::NoCard(name)) if name == "Nobody"
    ));
}

#[test]
fn writes_a_sprite_under_the_extension_its_bytes_call_for() {
    let scratch = Scratch::new("sprites-write");
    let data = scratch.open();
    let sprites = card(data.clone());

    let written = sprites
        .write(CARD, "joy", &picture(ImageFormat::Jpeg))
        .expect("the sprite is written");

    assert_eq!(
        (written.label.as_str(), written.name.as_str()),
        ("joy", "joy")
    );
    assert!(written.version > 0, "a written sprite is dated");
    let folder = data.file(Kind::Characters, &[CARD]).expect("the folder");
    assert_eq!(names(&folder), ["joy.jpg"]);
    let read = sprites.read(CARD, "joy").expect("the sprite is read");
    assert_eq!(read.mime, "image/jpeg");
    assert_eq!(read.bytes, picture(ImageFormat::Jpeg));
}

#[test]
fn a_sprite_of_that_name_is_replaced_whatever_its_extension_was() {
    let scratch = Scratch::new("sprites-replace");
    let data = scratch.open();
    let sprites = card(data.clone());
    fill(&data, &[("joy.webp", &picture(ImageFormat::WebP))]);

    sprites
        .write(CARD, "joy", &picture(ImageFormat::Png))
        .expect("the sprite is written");

    let folder = data.file(Kind::Characters, &[CARD]).expect("the folder");
    assert_eq!(names(&folder), ["joy.png"]);
}

#[test]
fn a_body_that_is_no_picture_is_turned_down() {
    let scratch = Scratch::new("sprites-not-a-picture");
    let data = scratch.open();
    let sprites = card(data.clone());

    let refused = sprites.write(CARD, "joy", b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>");

    assert!(matches!(refused, Err(SpriteError::NotAPicture)));
    let folder = data.file(Kind::Characters, &[CARD]).expect("the folder");
    assert!(!folder.exists(), "nothing was written");
}

#[test]
fn a_write_that_fails_leaves_the_label_the_sprite_it_had() {
    let scratch = Scratch::new("sprites-write-fails");
    let data = scratch.open();
    let sprites = card(data.clone());
    fill(&data, &[("joy.jpg", &picture(ImageFormat::Jpeg))]);
    let folder = data.file(Kind::Characters, &[CARD]).expect("the folder");
    std::fs::create_dir(folder.join("joy.png")).expect("a folder in the way of the new file");

    let refused = sprites.write(CARD, "joy", &picture(ImageFormat::Png));

    assert!(refused.is_err(), "a file cannot be written over a folder");
    assert!(
        folder.join("joy.jpg").is_file(),
        "the sprite the label had is still there"
    );
}

#[test]
fn unpacks_every_picture_of_a_pack_and_skips_the_rest() {
    let scratch = Scratch::new("sprites-pack");
    let data = scratch.open();
    let sprites = card(data.clone());
    let png = picture(ImageFormat::Png);
    fill(&data, &[("joy.jpg", &picture(ImageFormat::Jpeg))]);
    let zip = pack(&[
        ("joy.png", png.as_slice()),
        ("sprites/anger-1.png", png.as_slice()),
        ("__MACOSX/joy.png", b"a resource fork"),
        ("readme.txt", b"not a picture"),
    ]);

    let written = sprites.unpack(CARD, &zip).expect("the pack is unpacked");

    assert_eq!(
        written
            .iter()
            .map(|sprite| sprite.name.as_str())
            .collect::<Vec<_>>(),
        ["joy", "anger-1"]
    );
    let folder = data.file(Kind::Characters, &[CARD]).expect("the folder");
    assert_eq!(
        names(&folder),
        ["anger-1.png", "joy.png"],
        "a picture in a folder lands beside the others, and the replaced JPEG is gone"
    );
    assert_eq!(
        labelled(&sprites),
        [
            ("anger".to_owned(), "anger-1".to_owned()),
            ("joy".to_owned(), "joy".to_owned()),
        ]
    );
}

#[test]
fn an_entry_named_like_a_picture_whose_bytes_are_none_is_skipped() {
    let scratch = Scratch::new("sprites-pack-liar");
    let data = scratch.open();
    let sprites = card(data.clone());
    let png = picture(ImageFormat::Png);
    let zip = pack(&[
        ("anger.png", b"PNG in name only"),
        ("joy.png", png.as_slice()),
    ]);

    let written = sprites.unpack(CARD, &zip).expect("the pack is unpacked");

    assert_eq!(
        written
            .iter()
            .map(|sprite| sprite.name.as_str())
            .collect::<Vec<_>>(),
        ["joy"],
        "the entry that is no picture is skipped and the rest is kept"
    );
    let folder = data.file(Kind::Characters, &[CARD]).expect("the folder");
    assert_eq!(names(&folder), ["joy.png"]);
}

#[test]
fn a_pack_with_no_picture_is_turned_down() {
    let scratch = Scratch::new("sprites-pack-empty");
    let data = scratch.open();
    let sprites = card(data);

    let refused = sprites.unpack(CARD, &pack(&[("readme.txt", b"nothing to see")]));

    assert!(matches!(refused, Err(SpriteError::EmptyPack)));
    assert!(matches!(
        sprites.unpack(CARD, b"not a zip at all"),
        Err(SpriteError::NotAPack(_))
    ));
}

#[test]
fn deletes_the_sprite_of_that_name_and_leaves_its_alternates() {
    let scratch = Scratch::new("sprites-delete");
    let data = scratch.open();
    let sprites = card(data.clone());
    let png = picture(ImageFormat::Png);
    fill(&data, &[("joy.png", &png), ("joy-1.png", &png)]);

    sprites.delete(CARD, "joy").expect("the sprite is deleted");

    let folder = data.file(Kind::Characters, &[CARD]).expect("the folder");
    assert_eq!(names(&folder), ["joy-1.png"]);
    assert!(matches!(
        sprites.delete(CARD, "joy"),
        Err(SpriteError::Missing { .. })
    ));
}

#[test]
fn a_name_that_climbs_out_of_the_folder_reaches_nothing() {
    let scratch = Scratch::new("sprites-escape");
    let data = scratch.open();
    let sprites = card(data.clone());
    fill(&data, &[("joy.png", &picture(ImageFormat::Png))]);

    assert!(matches!(
        sprites.read(CARD, "../Bea"),
        Err(SpriteError::Missing { .. })
    ));
    assert!(
        data.file(Kind::Characters, &[&format!("{CARD}.png")])
            .expect("the card file")
            .is_file(),
        "the card itself is untouched"
    );
}
