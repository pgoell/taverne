use std::fs;

use axum::http::{StatusCode, header};
use serde_json::json;
use taverne::format::chat::{Chat, Header};
use taverne::store::settings::file::Settings;
use taverne::store::settings::personas;

use taverne::api::app::document;
use taverne::store::data_dir::Kind;

use crate::{CARD, CHAT_NAME, Fixture, ask, delete, fetch, get, named, picture, put, send, size};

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

#[tokio::test]
async fn locks_a_background_to_one_chat_as_sillytavern_writes_it() {
    let fixture = Fixture::new("chats-background");

    let (status, _) = put(
        fixture.app(),
        &path("background"),
        json!({"name": "rainy night.jpg"}),
    )
    .await;

    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        locked(&fixture, "custom_background"),
        Some(r#"url("backgrounds/rainy%20night.jpg")"#.to_owned())
    );

    put(fixture.app(), &path("background"), json!({"name": null})).await;

    assert_eq!(locked(&fixture, "custom_background"), None);
}

#[tokio::test]
async fn uploads_lists_renames_and_deletes_backgrounds() {
    let fixture = Fixture::new("backgrounds");
    let app = || fixture.app();
    let bytes = picture(64, 36, [10, 10, 10]);

    let (stored, answer, _) = send(
        app(),
        "PUT",
        "/api/backgrounds/hall.png",
        "image/png",
        bytes.clone(),
    )
    .await;
    send(
        app(),
        "PUT",
        "/api/backgrounds/attic.png",
        "image/png",
        bytes.clone(),
    )
    .await;
    let (refused, _, _) = send(
        app(),
        "PUT",
        "/api/backgrounds/notes.txt",
        "text/plain",
        bytes.clone(),
    )
    .await;
    let (_, listed) = get(app(), "/api/backgrounds").await;
    let (status, headers, served) = fetch(app(), "/api/backgrounds/hall.png").await;

    assert_eq!(stored, StatusCode::OK);
    assert_eq!(answer[header::CONTENT_TYPE], "application/json");
    assert_eq!(refused, StatusCode::BAD_REQUEST);
    assert_eq!(listed, json!(["attic.png", "hall.png"]));
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "image/png");
    assert_eq!(served.to_vec(), bytes);

    let rename = |to: &str| {
        ask(
            app(),
            "POST",
            "/api/backgrounds/hall.png/rename",
            Some(json!({"name": to})),
        )
    };
    let (taken, _) = rename("attic.png").await;
    let (renamed, named_now) = rename("great hall.png").await;
    let (gone, _) = rename("cellar.png").await;

    assert_eq!(taken, StatusCode::CONFLICT);
    assert_eq!(renamed, StatusCode::OK);
    assert_eq!(named_now, json!({"name": "great hall.png"}));
    assert_eq!(gone, StatusCode::NOT_FOUND);

    let (deleted, _) = delete(app(), "/api/backgrounds/attic.png").await;
    let (missing, _) = delete(app(), "/api/backgrounds/attic.png").await;
    let (_, listed) = get(app(), "/api/backgrounds").await;

    assert_eq!(deleted, StatusCode::NO_CONTENT);
    assert_eq!(missing, StatusCode::NOT_FOUND);
    assert_eq!(listed, json!(["great hall.png"]));
}

#[tokio::test]
async fn keeps_a_background_thumbnail_in_its_proportions_until_it_changes() {
    let fixture = Fixture::new("backgrounds-thumbnail");
    let path = "/api/backgrounds/wide.png";
    let thumbnail = "/api/backgrounds/wide.png/thumbnail";
    let kept = named(&fixture.data(), Kind::ThumbnailsBg, "wide.png");
    send(
        fixture.app(),
        "PUT",
        path,
        "image/png",
        picture(320, 90, [5, 5, 5]),
    )
    .await;

    let (status, headers, first) = fetch(fixture.app(), thumbnail).await;
    fs::write(&kept, b"kept bytes").expect("the kept thumbnail is replaced");
    let (_, _, cached) = fetch(fixture.app(), thumbnail).await;
    send(
        fixture.app(),
        "PUT",
        path,
        "image/png",
        picture(90, 160, [5, 5, 5]),
    )
    .await;
    let (_, _, remade) = fetch(fixture.app(), thumbnail).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "image/jpeg");
    assert_eq!(size(&first), (226, 64));
    assert_eq!(&cached[..], b"kept bytes");
    assert_eq!(size(&remade), (90, 160));
}

#[test]
fn the_document_describes_the_background_routes() {
    let described: serde_json::Value = serde_json::from_str(document()).expect("JSON");
    let paths = &described["paths"];
    for (path, method) in [
        ("/api/backgrounds", "get"),
        ("/api/backgrounds/{name}", "get"),
        ("/api/backgrounds/{name}", "put"),
        ("/api/backgrounds/{name}", "delete"),
        ("/api/backgrounds/{name}/rename", "post"),
        ("/api/backgrounds/{name}/thumbnail", "get"),
        ("/api/characters/{card}/chats/{chat}/background", "put"),
    ] {
        assert!(
            paths[path][method].is_object(),
            "{method} {path} is undocumented"
        );
    }
}
