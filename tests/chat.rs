use serde_json::json;
use taverne::chat;

const STORED: &str = "{\"chat_metadata\":{\"integrity\":\"abc\"},\"user_name\":\"unused\",\"character_name\":\"unused\"}\n{\"name\":\"Ada\",\"is_user\":false,\"mes\":\"Hello\",\"x-own\":1}";

#[test]
fn a_chat_round_trips_byte_for_byte() {
    assert_eq!(chat::render(&chat::parse(STORED)), STORED);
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
