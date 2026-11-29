use serde_json::Value;

use taverne::format::chat::{Speaker, Timestamp};
use taverne::store::chats::{ChatError, ChatInfo, Chats};

use super::{CARD, Fixture, LEGACY, SENT, touch};
use crate::Scratch;

fn ids(found: &[ChatInfo]) -> Vec<&str> {
    found.iter().map(|info| info.file_id.as_str()).collect()
}

fn one(found: &[ChatInfo], id: &str) -> ChatInfo {
    found
        .iter()
        .find(|info| info.file_id == id)
        .unwrap_or_else(|| panic!("a chat {id:?}"))
        .clone()
}

#[test]
fn lists_a_characters_chats_with_their_counts_and_last_message() {
    let fixture = Fixture::new("chats-list");

    let found = fixture.chats().list(CARD).expect("the chats");

    assert_eq!(ids(&found), ["escapes", "greeting", "legacy"]);
    let greeting = one(&found, "greeting");
    assert_eq!(greeting.file_name, "greeting.jsonl");
    assert_eq!(greeting.file_size, "680B");
    assert_eq!(greeting.chat_items, 4);
    assert_eq!(greeting.mes, "Raw text");
    assert_eq!(greeting.last_mes, Value::from("2026-01-05T09:05:00.000Z"));
}

#[test]
fn keeps_a_numeric_send_date_as_the_file_holds_it() {
    let fixture = Fixture::new("chats-numeric-date");

    let legacy = one(&fixture.chats().list(CARD).expect("the chats"), "legacy");

    assert_eq!(legacy.chat_items, 1);
    assert_eq!(legacy.mes, "Just one line.");
    assert_eq!(legacy.last_mes, Value::from(1_767_610_800_000_i64));
}

#[test]
fn shows_the_files_own_time_for_a_chat_that_holds_no_message() {
    let fixture = Fixture::new("chats-empty");
    let header = LEGACY.split('\n').next().expect("a header line");
    fixture.store("alone", header);
    fixture.store("nothing", "");
    let when = Timestamp::from_unix_millis(1_767_610_800_042);
    touch(&fixture.path("alone"), when);
    touch(&fixture.path("nothing"), when);

    let found = fixture.chats().list(CARD).expect("the chats");

    let alone = one(&found, "alone");
    assert_eq!(alone.chat_items, 0);
    assert_eq!(alone.mes, "[The message is empty]");
    assert_eq!(alone.last_mes, Value::from("2026-01-05T11:00:00.042Z"));
    let nothing = one(&found, "nothing");
    assert_eq!(nothing.chat_items, 0);
    assert_eq!(nothing.mes, "[The chat is empty]");
    assert_eq!(nothing.file_size, "0B");
    assert_eq!(nothing.last_mes, Value::from("2026-01-05T11:00:00.042Z"));
}

/// `bytes.format` rounds the two decimals half up, so 1152 bytes is 1.13KB and
/// not the 1.12KB that rounding half to even gives.
#[test]
fn formats_a_size_as_the_bytes_package_does() {
    let fixture = Fixture::new("chats-size");
    for (chat, size) in [("kilo", 1152), ("round", 2048), ("mega", 1_234_567)] {
        fixture.store(chat, &padded(size));
    }

    let found = fixture.chats().list(CARD).expect("the chats");

    assert_eq!(one(&found, "kilo").file_size, "1.13KB");
    assert_eq!(one(&found, "round").file_size, "2KB");
    assert_eq!(one(&found, "mega").file_size, "1.18MB");
}

/// A two line chat of exactly `size` bytes, padded inside its message.
fn padded(size: usize) -> String {
    let header = r#"{"user_name":"User","chat_metadata":{}}"#;
    let open = r#"{"name":"Ada","mes":""#;
    let close = r#""}"#;
    let room = size - header.len() - open.len() - close.len() - 1;
    format!("{header}\n{open}{}{close}", "x".repeat(room))
}

#[test]
fn has_no_chats_for_a_character_that_was_never_chatted_with() {
    let scratch = Scratch::new("chats-none");

    let found = Chats::new(scratch.open()).list("Nobody").expect("no chats");

    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn loads_a_chat_with_its_header_and_messages() {
    let fixture = Fixture::new("chats-load");

    let held = fixture.chats().read(CARD, "greeting").expect("the chat");

    assert_eq!(held.len(), 4);
    let header = held.header().expect("a header");
    assert_eq!(
        header.metadata().and_then(|data| data.get("integrity")),
        Some(&Value::from("8f14e45fceea167a"))
    );
    let first = held.message(0).expect("the first message");
    assert_eq!(first.speaker(), Speaker::Character("Ada"));
    assert_eq!(first.text(), "Hello there.");
    assert_eq!(
        first.send_date().map(|sent| sent.time.unix_millis()),
        Some(SENT[0])
    );
    assert!(held.message(2).expect("the third message").hidden());
}

#[test]
fn loading_a_chat_that_is_not_there_is_an_error() {
    let fixture = Fixture::new("chats-load-missing");

    let error = fixture
        .chats()
        .read(CARD, "nowhere")
        .expect_err("no such chat");

    assert!(
        matches!(&error, ChatError::Missing(chat) if chat == "nowhere"),
        "{error}"
    );
}

#[test]
fn exports_the_messages_that_go_into_the_prompt_as_text() {
    let fixture = Fixture::new("chats-export");

    let text = fixture.chats().export(CARD, "greeting").expect("the text");

    assert_eq!(
        text,
        "Ada: Hello there.\n\nUser: Hi, Ada.\nHow are you?\n\nAda: Shown instead.\n\n"
    );
}
