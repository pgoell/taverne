use serde_json::json;
use taverne::chat;

const STORED: &str = "{\"chat_metadata\":{\"integrity\":\"abc\"},\"user_name\":\"unused\",\"character_name\":\"unused\"}\n{\"name\":\"Ada\",\"is_user\":false,\"mes\":\"Hello\",\"x-own\":1}";

#[track_caller]
fn assert_round_trips(stored: &str) {
    assert_eq!(chat::render(&chat::parse(stored)), stored);
}

#[test]
fn a_chat_round_trips_byte_for_byte() {
    assert_round_trips(STORED);
}

#[test]
fn broken_and_empty_lines_are_dropped() {
    let lines = chat::parse("{\"mes\":\"a\"}\r\nnot json\n\nnull\n0\n{\"mes\":\"b\"}\n");
    assert_eq!(lines, vec![json!({"mes": "a"}), json!({"mes": "b"})]);
}

#[test]
fn an_empty_file_is_an_empty_chat() {
    assert!(chat::parse("").is_empty());
    assert_eq!(chat::render(&[]), "");
}

#[test]
fn a_lone_high_surrogate_escape_survives() {
    assert_round_trips("{\"mes\":\"a \\ud83d b\"}");
}

#[test]
fn a_lone_low_surrogate_escape_survives() {
    assert_round_trips("{\"mes\":\"\\udc00\"}");
}

#[test]
fn a_low_surrogate_escape_before_a_high_one_survives() {
    assert_round_trips("{\"mes\":\"\\ude00\\ud83d\"}");
}

#[test]
fn a_lone_surrogate_escape_in_a_key_survives() {
    assert_round_trips("{\"\\ud83d\":\"a\",\"mes\":\"b\"}");
}

#[test]
fn an_uppercase_lone_surrogate_escape_is_stored_in_lowercase() {
    let lines = chat::parse("{\"mes\":\"\\uD83D\"}");
    assert_eq!(chat::render(&lines), "{\"mes\":\"\\ud83d\"}");
}

#[test]
fn a_surrogate_pair_becomes_its_character() {
    let lines = chat::parse("{\"mes\":\"\\ud83d\\ude00\"}");
    assert_eq!(lines, vec![json!({"mes": "\u{1F600}"})]);
    assert_eq!(chat::render(&lines), "{\"mes\":\"\u{1F600}\"}");
}

#[test]
fn an_escaped_last_code_point_becomes_the_character() {
    let lines = chat::parse("{\"mes\":\"\\udbff\\udfff\"}");
    assert_eq!(chat::render(&lines), "{\"mes\":\"\u{10FFFF}\"}");
}

#[test]
fn an_escaped_backslash_before_a_surrogate_escape_stays_text() {
    let stored = "{\"mes\":\"\\\\ud83d\"}";
    assert_eq!(chat::parse(stored), vec![json!({"mes": "\\ud83d"})]);
    assert_round_trips(stored);
}

#[test]
fn the_last_code_point_and_private_use_characters_survive() {
    assert_round_trips("{\"mes\":\"\u{10FFFF}\u{F0000}\u{10FFFF}\u{F07FF}\"}");
    assert_round_trips("{\"mes\":\"\u{10FFFE}\u{FFFFF}\"}");
    assert_round_trips("{\"mes\":\"\u{10FFFF}\\ud83d\u{10FFFF}\"}");
}
