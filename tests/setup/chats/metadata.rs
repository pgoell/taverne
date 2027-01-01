use std::fs;

use axum::http::{StatusCode, header};
use serde_json::{Value, json};
use taverne::format::chat::{Chat, Header};
use taverne::prompt::injection::note::Note;
use taverne::prompt::injection::prompts::Place;
use taverne::store::settings::file::Settings;
use taverne::store::settings::personas;

use taverne::api::app::document;
use taverne::store::data_dir::Kind;

use super::{BEA, bea, route, start};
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

/// A fixture and a fresh chat of [`BEA`] in it, with the revision it was
/// written at. The fixture's own chat holds a lone surrogate escape, which no
/// JSON reader takes, so the author's note tests read a chat without one.
async fn chat_of_bea(label: &str) -> (Fixture, String, String) {
    let fixture = Fixture::new(label);
    bea(&fixture);
    let (chat, revision) = start(&fixture, BEA, json!({})).await;
    (fixture, chat, revision)
}

/// Every `chat_metadata` key of one of [`BEA`]'s chats, as the file holds it.
fn metadata(fixture: &Fixture, chat: &str) -> serde_json::Map<String, Value> {
    let file = fixture
        .data()
        .file(Kind::Chats, &[BEA, &format!("{chat}.jsonl")])
        .expect("a chat path");
    Chat::parse(&fixture.text(&file))
        .header()
        .and_then(Header::metadata)
        .expect("the chat holds a header with metadata")
        .clone()
}

/// A whole author's note, as the panel sends one.
fn note(revision: &str) -> Value {
    json!({
        "revision": revision,
        "prompt": "Keep the rain falling.",
        "interval": 3,
        "position": 1,
        "depth": 2,
        "role": 1,
    })
}

/// The note the route wrote, as a read of the chat answers it.
fn written_note() -> Value {
    json!({
        "prompt": "Keep the rain falling.",
        "interval": 3,
        "position": 1,
        "depth": 2,
        "role": 1,
    })
}

/// The note a chat that names none is read with: SillyTavern's own defaults,
/// since the fixture's settings name no `note.default*` but the empty text.
#[tokio::test]
async fn reads_the_authors_note_a_chat_that_names_none_falls_back_to() {
    let (fixture, chat, _) = chat_of_bea("chats-note-defaults").await;

    let (status, page) = get(fixture.app(), &route(BEA, &chat, "")).await;

    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(
        page["note"],
        json!({"prompt": "", "interval": 1, "position": 1, "depth": 4, "role": 0}),
        "{page}"
    );
}

#[tokio::test]
async fn sets_the_authors_note_of_a_chat_and_reads_it_back() {
    let (fixture, chat, revision) = chat_of_bea("chats-note").await;

    let (status, body) = put(fixture.app(), &route(BEA, &chat, "/note"), note(&revision)).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    let moved = body["revision"].as_str().expect("a revision");
    assert_ne!(moved, revision, "the chat kept its revision after a write");
    let (read, page) = get(fixture.app(), &route(BEA, &chat, "")).await;
    assert_eq!(read, StatusCode::OK, "{page}");
    assert_eq!(page["note"], written_note(), "{page}");
    assert_eq!(page["revision"], moved, "{page}");
}

/// The note is written under SillyTavern's own five keys, in the value types
/// `authors-note.js` writes, so SillyTavern reads the same note back. The
/// keys the chat already held stay where they were.
#[tokio::test]
async fn writes_the_authors_note_under_sillytaverns_keys_and_value_types() {
    let (fixture, chat, revision) = chat_of_bea("chats-note-keys").await;

    put(fixture.app(), &route(BEA, &chat, "/note"), note(&revision)).await;

    let held = metadata(&fixture, &chat);
    assert_eq!(held["note_prompt"], json!("Keep the rain falling."));
    assert_eq!(held["note_interval"], json!(3));
    assert_eq!(held["note_position"], json!(1));
    assert_eq!(held["note_depth"], json!(2));
    assert_eq!(held["note_role"], json!(1));
    assert!(
        held["note_prompt"].is_string() && held["note_interval"].is_number(),
        "the note is held in the wrong value types: {held:?}"
    );
    assert!(
        held.contains_key("integrity"),
        "the key the chat already held is gone: {held:?}"
    );
}

/// What the prompt builder reads is what the route wrote, which is the point
/// of writing SillyTavern's keys rather than keys of taverne's own.
#[tokio::test]
async fn the_authors_note_a_chat_is_set_with_is_the_one_the_prompt_builder_reads() {
    let (fixture, chat, revision) = chat_of_bea("chats-note-read-back").await;
    let settings = Settings::read(&fixture.data()).expect("the settings parse");

    put(fixture.app(), &route(BEA, &chat, "/note"), note(&revision)).await;

    let read = Note::read(Some(&metadata(&fixture, &chat)), &settings);
    assert_eq!(read.text, "Keep the rain falling.");
    assert_eq!(read.interval, 3);
    assert_eq!(read.place, Place::InChat);
    assert_eq!(read.depth, 2);
    assert_eq!(read.role, personas::Role::User);
    assert!(
        read.fires(3),
        "a note every third message did not fire on 3"
    );
}

#[tokio::test]
async fn refuses_an_authors_note_written_against_an_older_revision() {
    let (fixture, chat, revision) = chat_of_bea("chats-note-stale").await;
    let (ok, _) = put(fixture.app(), &route(BEA, &chat, "/note"), note(&revision)).await;
    assert_eq!(ok, StatusCode::OK);
    let mut again = note(&revision);
    again["prompt"] = json!("Written over the first.");

    let (status, body) = put(fixture.app(), &route(BEA, &chat, "/note"), again).await;

    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["error"]["code"], "conflict");
    assert_eq!(
        metadata(&fixture, &chat)["note_prompt"],
        json!("Keep the rain falling."),
        "the refused write still reached the file"
    );
}

#[tokio::test]
async fn answers_not_found_for_the_authors_note_of_a_chat_that_is_not_there() {
    let fixture = Fixture::new("chats-note-missing");

    let (status, body) = put(
        fixture.app(),
        &format!("/api/characters/{CARD}/chats/nowhere/note"),
        note("whatever"),
    )
    .await;

    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(body["error"]["code"], "not_found");
}

#[test]
fn the_document_describes_the_authors_note_routes() {
    let described: Value = serde_json::from_str(document()).expect("JSON");
    let paths = &described["paths"];
    for path in [
        "/api/characters/{card}/chats/{chat}/note",
        "/api/groups/{group}/chats/{chat}/note",
    ] {
        assert!(paths[path]["put"].is_object(), "put {path} is undocumented");
    }
    assert_eq!(
        described["components"]["schemas"]["chats.Page"]["properties"]["note"]["$ref"],
        "#/components/schemas/chats.Note"
    );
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
async fn an_svg_background_is_served_so_that_it_cannot_run() {
    let fixture = Fixture::new("background-svg");
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>"#;
    let (stored, _, _) = send(
        fixture.app(),
        "PUT",
        "/api/backgrounds/evil.svg",
        "image/svg+xml",
        svg.to_vec(),
    )
    .await;
    assert_eq!(stored, StatusCode::OK);

    for path in [
        "/api/backgrounds/evil.svg",
        "/api/backgrounds/evil.svg/thumbnail",
    ] {
        let (status, headers, _) = fetch(fixture.app(), path).await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(headers[header::CONTENT_TYPE], "image/svg+xml");
        assert_eq!(
            headers[header::CONTENT_SECURITY_POLICY],
            "sandbox; default-src 'none'"
        );
        assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    }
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
