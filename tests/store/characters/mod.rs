use std::fs;
use std::path::PathBuf;
use std::time::{Duration, UNIX_EPOCH};

use taverne::format::card::{self, Card};
use taverne::store::characters::{
    Character, CharacterError, Characters, Chats, humanized_time, iso_time,
};
use taverne::store::data_dir::{DataDir, DataDirError, Kind};

use crate::{Scratch, names};

const PIXEL: &[u8] = include_bytes!("../../card/pixel.png");

const SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

#[test]
fn lists_the_cards_it_wrote() {
    let scratch = Scratch::new("characters-list");
    let cards = Characters::new(scratch.open());

    cards.create(&named("Bo"), None).expect("Bo");
    cards.create(&named("Ada"), None).expect("Ada");

    let found = cards.list().expect("the cards");
    assert_eq!(stems(&found), ["Ada", "Bo"]);
    assert_eq!(found[0].card.name, "Ada");
    assert_eq!(found[0].card.description, "a tinkerer");
}

#[test]
fn numbers_a_name_that_is_taken() {
    let scratch = Scratch::new("characters-clash");
    let data = scratch.open();
    let cards = Characters::new(data.clone());

    let made: Vec<String> = (0..3)
        .map(|turn| {
            cards
                .create(&named("Ada"), None)
                .unwrap_or_else(|_| panic!("card {turn}"))
                .stem
        })
        .collect();

    assert_eq!(made, ["Ada", "Ada1", "Ada2"]);
    assert_eq!(
        names(&data.path(Kind::Characters)),
        ["Ada.png", "Ada1.png", "Ada2.png"]
    );
    assert_eq!(cards.read("Ada2").expect("Ada2").card.name, "Ada");
}

#[test]
fn stamps_a_new_card_as_sillytavern_does() {
    let scratch = Scratch::new("characters-stamp");
    let cards = Characters::new(scratch.open());

    let made = cards.create(&named("Ada"), None).expect("Ada");

    let created = made.card.unknown["create_date"]
        .as_str()
        .expect("a create_date")
        .to_owned();
    let chat = made.card.unknown["chat"]
        .as_str()
        .expect("a chat name")
        .to_owned();
    assert_eq!(shape_of(&created), "dddd-dd-ddTdd:dd:dd.dddZ", "{created}");
    assert_eq!(shape_of(&chat), "Ada - dddd-dd-dd@ddhddmddsdddms", "{chat}");
    let clock = created.rsplit_once(':').expect("a clock").1;
    let (second, milli) = clock
        .trim_end_matches('Z')
        .split_once('.')
        .expect("a second and its milliseconds");
    assert!(
        chat.ends_with(&format!("{second}s{milli}ms")),
        "two readings of the clock: {created} and {chat}"
    );
    assert_eq!(made.card.unknown["avatar"], "none");
    let stored = cards.read("Ada").expect("Ada").card;
    assert_eq!(stored.unknown["create_date"], created);
    assert_eq!(stored.unknown["chat"], chat);
}

#[test]
fn writes_a_create_date_as_sillytavern_does() {
    let noon = UNIX_EPOCH + Duration::from_millis(1_767_614_400_042);
    let christmas = UNIX_EPOCH + Duration::from_millis(1_798_156_800_007);

    assert_eq!(iso_time(noon), "2026-01-05T12:00:00.042Z");
    assert_eq!(iso_time(christmas), "2026-12-25T00:00:00.007Z");
}

#[test]
fn writes_a_chat_time_as_sillytavern_does() {
    let noon = humanized_time(UNIX_EPOCH + Duration::from_millis(1_767_614_400_042));
    let christmas = humanized_time(UNIX_EPOCH + Duration::from_millis(1_798_156_800_007));

    assert_eq!(shape_of(&noon), "dddd-dd-dd@ddhddmddsdddms", "{noon}");
    assert!(noon.starts_with("2026-01-0"), "{noon}");
    assert!(noon.ends_with("00s042ms"), "{noon}");
    assert!(christmas.starts_with("2026-12-2"), "{christmas}");
    assert!(christmas.ends_with("00s007ms"), "{christmas}");
}

#[test]
fn a_new_card_gets_a_picture_and_a_chats_folder() {
    let scratch = Scratch::new("characters-new");
    let data = scratch.open();
    let cards = Characters::new(data.clone());

    let made = cards.create(&named("Ada"), None).expect("Ada");

    let png = fs::read(card_path(&data, "Ada")).expect("the file");
    assert!(png.starts_with(SIGNATURE));
    assert!(png.windows(4).any(|kind| kind == b"IDAT"), "no image");
    assert_eq!(card::read(&png).expect("the card"), made.card);
    assert!(
        data.file(Kind::Chats, &["Ada"])
            .expect("a chats folder")
            .is_dir()
    );
    assert!(data.chats("Ada").expect("Ada's chats").is_empty());
}

#[test]
fn takes_the_file_name_sillytavern_gives_a_name() {
    let scratch = Scratch::new("characters-name");
    let data = scratch.open();
    let cards = Characters::new(data.clone());

    let made = cards.create(&named("Ada/Bo? "), None).expect("a card");
    let refused = cards.create(&named("con"), None);

    assert_eq!(made.stem, "AdaBo");
    assert_eq!(made.card.name, "AdaBo");
    assert_eq!(names(&data.path(Kind::Characters)), ["AdaBo.png"]);
    assert!(
        matches!(refused, Err(CharacterError::Data(DataDirError::Name(_)))),
        "{refused:?}"
    );
}

#[test]
fn an_edit_keeps_the_picture() {
    let scratch = Scratch::new("characters-edit");
    let data = scratch.open();
    let cards = Characters::new(data.clone());
    let made = cards.create(&named("Ada"), Some(PIXEL)).expect("Ada");

    let changed = Card {
        description: "a sharp one".to_owned(),
        ..made.card.clone()
    };
    cards.edit("Ada", &changed).expect("the edit");

    let png = fs::read(card_path(&data, "Ada")).expect("the file");
    assert!(png.starts_with(picture_of(PIXEL)), "the picture changed");
    let stored = cards.read("Ada").expect("Ada").card;
    assert_eq!(stored.description, "a sharp one");
    assert_eq!(stored.unknown["chat"], made.card.unknown["chat"]);
    assert_eq!(names(&data.path(Kind::Characters)), ["Ada.png"]);
}

#[test]
fn a_new_picture_keeps_the_card_and_the_file_name() {
    let scratch = Scratch::new("characters-picture");
    let data = scratch.open();
    let cards = Characters::new(data.clone());
    let made = cards.create(&named("Ada"), None).expect("Ada");

    cards.set_picture("Ada", PIXEL).expect("the picture");

    let png = fs::read(card_path(&data, "Ada")).expect("the file");
    assert!(
        png.starts_with(picture_of(PIXEL)),
        "the picture is not there"
    );
    assert_eq!(cards.read("Ada").expect("Ada").card, made.card);
    assert_eq!(names(&data.path(Kind::Characters)), ["Ada.png"]);
}

#[test]
fn a_rename_moves_the_card_and_its_chats_and_leaves_nothing() {
    let scratch = Scratch::new("characters-rename");
    let data = scratch.open();
    let cards = Characters::new(data.clone());
    cards.create(&named("Ada"), None).expect("Ada");
    let chat = data
        .file(
            Kind::Chats,
            &["Ada", "Ada - 2026-1-5 @12h 00m 00s 000ms.jsonl"],
        )
        .expect("a chat file name");
    data.write(&chat, &mut &br#"{"name":"Ada"}"#[..])
        .expect("a chat");

    let renamed = cards.rename("Ada", "Bo").expect("the rename");

    assert_eq!(renamed.stem, "Bo");
    assert_eq!(renamed.card.name, "Bo");
    assert_eq!(names(&data.path(Kind::Characters)), ["Bo.png"]);
    assert_eq!(names(&data.path(Kind::Chats)), ["Bo"]);
    let moved = data.chats("Bo").expect("Bo's chats");
    assert_eq!(moved.len(), 1);
    assert_eq!(
        fs::read_to_string(&moved[0]).expect("the chat"),
        r#"{"name":"Ada"}"#
    );
    assert_eq!(cards.read("Bo").expect("Bo").card, renamed.card);
    let gone = cards.read("Ada");
    assert!(matches!(gone, Err(CharacterError::Missing(_))), "{gone:?}");
}

#[test]
fn a_rename_numbers_a_name_that_is_taken() {
    let scratch = Scratch::new("characters-rename-clash");
    let data = scratch.open();
    let cards = Characters::new(data.clone());
    cards.create(&named("Ada"), None).expect("Ada");
    cards.create(&named("Bo"), None).expect("Bo");

    let renamed = cards.rename("Ada", "Bo").expect("the rename");

    assert_eq!(renamed.stem, "Bo1");
    assert_eq!(renamed.card.name, "Bo");
    assert_eq!(names(&data.path(Kind::Characters)), ["Bo.png", "Bo1.png"]);
    assert_eq!(names(&data.path(Kind::Chats)), ["Bo", "Bo1"]);
}

#[test]
fn a_delete_keeps_the_chats_unless_it_is_asked_for_them() {
    let scratch = Scratch::new("characters-delete");
    let data = scratch.open();
    let cards = Characters::new(data.clone());
    for name in ["Ada", "Bo"] {
        cards.create(&named(name), None).expect(name);
        let chat = data
            .file(Kind::Chats, &[name, "a chat.jsonl"])
            .expect("a chat file name");
        data.write(&chat, &mut &b"{}"[..]).expect("a chat");
    }

    cards.delete("Ada", Chats::Keep).expect("Ada goes");
    cards
        .delete("Bo", Chats::Delete)
        .expect("Bo goes with its chats");

    assert!(names(&data.path(Kind::Characters)).is_empty());
    assert_eq!(names(&data.path(Kind::Chats)), ["Ada"]);
    assert_eq!(data.chats("Ada").expect("Ada's chats").len(), 1);
    let again = cards.delete("Ada", Chats::Keep);
    assert!(
        matches!(again, Err(CharacterError::Missing(_))),
        "{again:?}"
    );
}

#[test]
fn a_file_that_holds_no_card_is_left_out_of_the_list() {
    let scratch = Scratch::new("characters-unreadable");
    let data = scratch.open();
    let cards = Characters::new(data.clone());
    cards.create(&named("Ada"), None).expect("Ada");
    for (name, bytes) in [("broken.png", &b"not a png"[..]), ("plain.png", PIXEL)] {
        let path = data.file(Kind::Characters, &[name]).expect(name);
        data.write(&path, &mut &bytes[..]).expect(name);
    }

    let found = cards.list().expect("the cards");

    assert_eq!(stems(&found), ["Ada"]);
    assert_eq!(
        names(&data.path(Kind::Characters)),
        ["Ada.png", "broken.png", "plain.png"]
    );
}

#[test]
fn an_operation_on_a_card_that_is_not_there_says_so() {
    let scratch = Scratch::new("characters-missing");
    let cards = Characters::new(scratch.open());

    let read = cards.read("Ada");
    let edited = cards.edit("Ada", &named("Ada"));
    let pictured = cards.set_picture("Ada", PIXEL);
    let renamed = cards.rename("Ada", "Bo");
    let deleted = cards.delete("Ada", Chats::Delete);

    assert!(matches!(read, Err(CharacterError::Missing(_))), "{read:?}");
    assert!(
        matches!(edited, Err(CharacterError::Missing(_))),
        "{edited:?}"
    );
    assert!(
        matches!(pictured, Err(CharacterError::Missing(_))),
        "{pictured:?}"
    );
    assert!(
        matches!(renamed, Err(CharacterError::Missing(_))),
        "{renamed:?}"
    );
    assert!(
        matches!(deleted, Err(CharacterError::Missing(_))),
        "{deleted:?}"
    );
    assert!(cards.list().expect("an empty folder").is_empty());
}

#[test]
fn a_picture_that_is_no_png_is_refused() {
    let scratch = Scratch::new("characters-no-png");
    let data = scratch.open();
    let cards = Characters::new(data.clone());

    let made = cards.create(&named("Ada"), Some(b"GIF89a"));

    assert!(matches!(made, Err(CharacterError::Given(_))), "{made:?}");
    assert!(cards.list().expect("the cards").is_empty());
    assert!(!data.path(Kind::Characters).exists());
}

fn named(name: &str) -> Card {
    Card {
        name: name.to_owned(),
        description: "a tinkerer".to_owned(),
        ..Card::default()
    }
}

fn stems(found: &[Character]) -> Vec<String> {
    found.iter().map(|one| one.stem.clone()).collect()
}

fn card_path(data: &DataDir, stem: &str) -> PathBuf {
    let file = format!("{stem}.png");
    data.file(Kind::Characters, &[file.as_str()])
        .expect("a card file name")
}

/// Every chunk of `png` but its last, which is where a card is written in, so
/// that a file holding this prefix holds the picture unchanged.
fn picture_of(png: &[u8]) -> &[u8] {
    &png[..png.len() - 12]
}

/// `text` with every digit as `d`, so that a test can say how many digits a
/// field has without saying which.
fn shape_of(text: &str) -> String {
    text.chars()
        .map(|letter| if letter.is_ascii_digit() { 'd' } else { letter })
        .collect()
}

mod sprites;
mod stats;
