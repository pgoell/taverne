use axum::http::StatusCode;
use serde_json::json;
use taverne::format::chat::{Chat, Header};
use taverne::store::settings::file::Settings;
use taverne::store::settings::personas;

use crate::{CARD, CHAT_NAME, Fixture, put};

fn locked(fixture: &Fixture, key: &str) -> Option<String> {
    let text = fixture.text(&fixture.chat());
    Chat::parse(&text)
        .header()
        .and_then(Header::metadata)?
        .get(key)?
        .as_str()
        .map(str::to_owned)
}

/// The chat's name holds spaces, as SillyTavern's own names do, so a request
/// for it carries them percent-encoded.
fn path(what: &str) -> String {
    let chat = CHAT_NAME.replace(' ', "%20");
    format!("/api/characters/{CARD}/chats/{chat}/{what}")
}

#[tokio::test]
async fn locks_a_persona_to_one_chat_and_unlocks_it() {
    let fixture = Fixture::new("chats-persona");

    let (status, _) = put(
        fixture.app(),
        &path("persona"),
        json!({"avatar": "zoe.png"}),
    )
    .await;

    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(locked(&fixture, "persona"), Some("zoe.png".to_owned()));

    let (status, _) = put(fixture.app(), &path("persona"), json!({})).await;

    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(locked(&fixture, "persona"), None);
}

/// The lock is what the prompt builder reads: a chat with one is written with
/// that persona rather than with the default one.
#[tokio::test]
async fn the_locked_persona_is_the_one_the_chat_is_written_with() {
    let fixture = Fixture::new("chats-persona-wins");
    let settings = Settings::read(&fixture.data()).expect("the settings parse");
    let header = |fixture: &Fixture| {
        taverne::format::chat::parse(&fixture.text(&fixture.chat()))
            .into_iter()
            .next()
            .expect("a header line")
    };
    assert_eq!(
        personas::for_chat(&settings, &header(&fixture)).map(|found| found.avatar),
        Some("ada.png".to_owned()),
        "the chat starts on the default persona"
    );

    put(
        fixture.app(),
        &path("persona"),
        json!({"avatar": "zoe.png"}),
    )
    .await;

    assert_eq!(
        personas::for_chat(&settings, &header(&fixture)).map(|found| found.avatar),
        Some("zoe.png".to_owned())
    );
}

#[tokio::test]
async fn links_a_lorebook_to_one_chat() {
    let fixture = Fixture::new("chats-world");

    let (status, _) = put(fixture.app(), &path("world"), json!({"name": "Lorebook"})).await;

    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(locked(&fixture, "world_info"), Some("Lorebook".to_owned()));
}

/// A chat holds escapes `serde_json` refuses and `JSON.parse` keeps. Writing a
/// lock reads and writes the whole file, so the messages have to come out of
/// it byte for byte.
#[tokio::test]
async fn writing_a_lock_leaves_the_messages_as_sillytavern_wrote_them() {
    let fixture = Fixture::new("chats-escapes");
    let before = fixture.text(&fixture.chat());
    assert!(before.contains(r"\ud83d"), "{before}");

    put(
        fixture.app(),
        &path("persona"),
        json!({"avatar": "zoe.png"}),
    )
    .await;

    let after = fixture.text(&fixture.chat());
    let (head, rest) = after.split_once('\n').expect("a header and a message");
    assert_eq!(
        head,
        r#"{"user_name":"User","character_name":"Ada","chat_metadata":{"integrity":"abc","persona":"zoe.png"}}"#
    );
    assert_eq!(rest, before.split_once('\n').expect("a message").1);
}

#[tokio::test]
async fn a_lock_on_a_chat_that_is_not_there_answers_not_found() {
    let fixture = Fixture::new("chats-gone");

    let (status, body) = put(
        fixture.app(),
        &format!("/api/characters/{CARD}/chats/Nothing/persona"),
        json!({"avatar": "zoe.png"}),
    )
    .await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "not_found");
}
