use taverne::format::chat::Timestamp;
use taverne::store::chats::{ChatError, Overwrite};
use taverne::store::data_dir::DataDirError;

use super::{CARD, Fixture, GREETING, LEGACY, header_of, kept};

const NOW: Timestamp = Timestamp::from_unix_millis(1_767_603_900_000);

#[test]
fn renames_a_chat_and_leaves_the_old_name_behind() {
    let fixture = Fixture::new("chats-rename");

    let named = fixture
        .chats()
        .rename(CARD, "greeting", "First evening")
        .expect("the rename");

    assert_eq!(named, "First evening");
    assert_eq!(fixture.stored("First evening"), GREETING);
    assert_eq!(
        kept(&fixture.folder(CARD)),
        ["First evening.jsonl", "escapes.jsonl", "legacy.jsonl"]
    );
}

/// `sanitize-filename` takes the characters a file name cannot hold out of the
/// new name, and the name the file ended up with is what comes back.
#[test]
fn answers_the_name_the_file_ended_up_with() {
    let fixture = Fixture::new("chats-rename-safe");

    let named = fixture
        .chats()
        .rename(CARD, "greeting", "First: evening?")
        .expect("the rename");

    assert_eq!(named, "First evening");
    assert_eq!(fixture.stored("First evening"), GREETING);
}

#[test]
fn renaming_a_chat_that_is_not_there_is_an_error() {
    let fixture = Fixture::new("chats-rename-missing");

    let error = fixture
        .chats()
        .rename(CARD, "nowhere", "Somewhere")
        .expect_err("no such chat");

    assert!(
        matches!(&error, ChatError::Missing(chat) if chat == "nowhere"),
        "{error}"
    );
}

#[test]
fn renaming_a_chat_onto_another_leaves_both_alone() {
    let fixture = Fixture::new("chats-rename-taken");

    let error = fixture
        .chats()
        .rename(CARD, "greeting", "legacy")
        .expect_err("the name is taken");

    assert!(
        matches!(&error, ChatError::Taken(chat) if chat == "legacy"),
        "{error}"
    );
    assert_eq!(fixture.stored("greeting"), GREETING);
    assert_eq!(fixture.stored("legacy"), LEGACY);
}

#[test]
fn deletes_a_chat() {
    let fixture = Fixture::new("chats-delete");

    fixture
        .chats()
        .delete(CARD, "greeting")
        .expect("the delete");

    assert_eq!(
        kept(&fixture.folder(CARD)),
        ["escapes.jsonl", "legacy.jsonl"]
    );
}

#[test]
fn deleting_a_chat_that_is_not_there_is_an_error() {
    let fixture = Fixture::new("chats-delete-missing");

    let error = fixture
        .chats()
        .delete(CARD, "nowhere")
        .expect_err("no such chat");

    assert!(
        matches!(&error, ChatError::Missing(chat) if chat == "nowhere"),
        "{error}"
    );
}

/// A name SillyTavern's `sanitize-filename` empties out reaches no file. A
/// Windows device name is one such name, whichever system taverne runs on.
#[test]
fn a_name_that_is_no_file_name_reaches_nothing() {
    let fixture = Fixture::new("chats-bad-name");

    let error = fixture.chats().read(CARD, "con").expect_err("no such chat");

    assert!(
        matches!(&error, ChatError::Data(DataDirError::Name(name)) if name == "con.jsonl"),
        "{error}"
    );
}

/// A name that tries to climb out of the folder loses its separators, so the
/// chat lands beside the others rather than anywhere else.
#[test]
fn a_name_that_could_climb_out_stays_in_the_characters_folder() {
    let fixture = Fixture::new("chats-climb");

    fixture
        .chats()
        .save(
            CARD,
            "../../escape",
            &header_of(GREETING),
            Overwrite::Forced,
            NOW,
        )
        .expect("the save goes through");

    assert_eq!(
        kept(&fixture.folder(CARD)),
        [
            "....escape.jsonl",
            "escapes.jsonl",
            "greeting.jsonl",
            "legacy.jsonl"
        ]
    );
}
