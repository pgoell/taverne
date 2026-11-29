use serde_json::{Map, Value};

use taverne::format::chat::{Chat, NewMessage, Speaker, Timestamp};
use taverne::store::chats::{ChatError, Overwrite};

use super::{CARD, ESCAPES, Fixture, GREETING, LEGACY, SENT, header_of, kept};

/// The moment every save in this file is named and throttled by.
const NOW: Timestamp = Timestamp::from_unix_millis(1_767_603_900_000);

/// The chat as a second program left it: the same chat, saved on with a new
/// integrity, which is what SillyTavern writes once it has taken the chat over.
fn elsewhere() -> String {
    GREETING.replace("8f14e45fceea167a", "0000000000000000")
}

fn replied(fixture: &Fixture, chat: &str) -> Chat {
    let mut held = fixture.chats().read(CARD, chat).expect("the chat");
    held.append(NewMessage::new(
        Speaker::User("User".to_owned()),
        "A late reply.".to_owned(),
        NOW,
    ));
    held
}

#[test]
fn refuses_a_save_over_a_chat_that_changed_on_disk() {
    let fixture = Fixture::new("chats-integrity");
    let held = replied(&fixture, "greeting");
    let taken = elsewhere();
    fixture.store("greeting", &taken);

    let error = fixture
        .chats()
        .save(CARD, "greeting", &held, Overwrite::Checked, NOW)
        .expect_err("the save is refused");

    assert!(
        matches!(&error, ChatError::Integrity(chat) if chat == "greeting"),
        "{error}"
    );
    assert_eq!(fixture.stored("greeting"), taken);
    assert!(kept(&fixture.backups()).is_empty());
}

#[test]
fn saves_over_a_chat_that_changed_on_disk_when_it_is_forced() {
    let fixture = Fixture::new("chats-forced");
    let held = replied(&fixture, "greeting");
    fixture.store("greeting", &elsewhere());

    fixture
        .chats()
        .save(CARD, "greeting", &held, Overwrite::Forced, NOW)
        .expect("the save goes through");

    assert_eq!(fixture.stored("greeting"), held.render());
    assert_eq!(kept(&fixture.backups()).len(), 1);
}

#[test]
fn saves_over_the_chat_it_read() {
    let fixture = Fixture::new("chats-save");
    let held = replied(&fixture, "greeting");

    fixture
        .chats()
        .save(CARD, "greeting", &held, Overwrite::Checked, NOW)
        .expect("the save goes through");

    let stored = fixture.stored("greeting");
    assert_eq!(stored, held.render());
    assert!(stored.starts_with(GREETING), "{stored}");
    assert!(
        stored.ends_with(r#""mes":"A late reply.","extra":{}}"#),
        "{stored}"
    );
}

/// A chat written before SillyTavern had the check names no integrity, and
/// `trySaveChat` then skips the check rather than refusing every save.
#[test]
fn saves_a_chat_that_names_no_integrity_without_checking() {
    let fixture = Fixture::new("chats-legacy");
    let held = replied(&fixture, "legacy");
    fixture.store(
        "legacy",
        &LEGACY.replace("Just one line.", "Someone else wrote this."),
    );

    fixture
        .chats()
        .save(CARD, "legacy", &held, Overwrite::Checked, NOW)
        .expect("the save goes through");

    assert_eq!(fixture.stored("legacy"), held.render());
}

/// `checkChatIntegrity` fails a non-empty file whose first line is no chat
/// header, so that overwriting a half-written file takes a confirmation.
#[test]
fn refuses_a_save_over_a_file_whose_header_is_broken() {
    let fixture = Fixture::new("chats-broken");
    let held = replied(&fixture, "greeting");
    fixture.store("greeting", "{\"user_name\":\"Us");

    let error = fixture
        .chats()
        .save(CARD, "greeting", &held, Overwrite::Checked, NOW)
        .expect_err("the save is refused");

    assert!(matches!(error, ChatError::Integrity(_)), "{error}");
}

#[test]
fn saves_a_chat_that_is_not_there_yet() {
    let fixture = Fixture::new("chats-fresh");
    let held = replied(&fixture, "greeting");

    fixture
        .chats()
        .save(CARD, "fresh", &held, Overwrite::Checked, NOW)
        .expect("the save goes through");

    assert_eq!(fixture.stored("fresh"), held.render());
}

/// The messages of `greeting.jsonl`, built through taverne's own API rather
/// than read from the file, so that the comparison below is against what
/// SillyTavern wrote and not a round trip.
fn greeting_messages() -> Vec<NewMessage> {
    let mut shown = Map::new();
    shown.insert("display_text".to_owned(), Value::from("Shown instead."));
    let mut note = NewMessage::new(
        Speaker::Character("Ada".to_owned()),
        "A note nobody prompts with.".to_owned(),
        Timestamp::from_unix_millis(SENT[2]),
    );
    note.hidden = true;
    let mut last = NewMessage::new(
        Speaker::Character("Ada".to_owned()),
        "Raw text".to_owned(),
        Timestamp::from_unix_millis(SENT[3]),
    );
    last.extra = shown;
    vec![
        NewMessage::new(
            Speaker::Character("Ada".to_owned()),
            "Hello there.".to_owned(),
            Timestamp::from_unix_millis(SENT[0]),
        ),
        NewMessage::new(
            Speaker::User("User".to_owned()),
            "Hi, Ada.\nHow are you?".to_owned(),
            Timestamp::from_unix_millis(SENT[1]),
        ),
        note,
        last,
    ]
}

#[test]
fn writes_what_sillytavern_writes_for_the_same_messages() {
    let fixture = Fixture::new("chats-bytes");
    let mut held = header_of(GREETING);
    for message in greeting_messages() {
        held.append(message);
    }

    fixture
        .chats()
        .save(CARD, "built", &held, Overwrite::Checked, NOW)
        .expect("the save goes through");

    assert_eq!(fixture.stored("built"), GREETING);
}

/// A lone surrogate escape, an astral character and a tab survive a load and a
/// save, which the file's own bytes prove.
#[test]
fn saves_a_chat_it_loaded_byte_for_byte() {
    let fixture = Fixture::new("chats-escapes");
    let held = fixture.chats().read(CARD, "escapes").expect("the chat");

    fixture
        .chats()
        .save(CARD, "escapes", &held, Overwrite::Checked, NOW)
        .expect("the save goes through");

    assert_eq!(fixture.stored("escapes"), ESCAPES);
}
