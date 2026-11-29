use std::fs;

use axum::http::{StatusCode, header};
use serde_json::json;
use taverne::store::settings::file::Settings;
use taverne::store::settings::personas;

use taverne::api::app::document;
use taverne::store::data_dir::Kind;

use crate::{Fixture, delete, fetch, get, named, picture, put, send, size};

#[tokio::test]
async fn lists_every_persona_with_the_selected_and_the_default_one() {
    let fixture = Fixture::new("personas-list");

    let (status, body) = get(fixture.app(), "/api/personas").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["active"], "user-default.png");
    assert_eq!(body["default"], "ada.png");
    let avatars: Vec<&str> = body["personas"]
        .as_array()
        .expect("a list")
        .iter()
        .map(|shown| shown["avatar"].as_str().expect("an avatar"))
        .collect();
    assert_eq!(
        avatars,
        ["user-default.png", "ada.png", "はるか.png", "zoe.png"]
    );
    assert_eq!(
        body["personas"][1],
        json!({
            "avatar": "ada.png",
            "name": "Ada Lovelace",
            "description": "A mathematician who writes \"notes\" on an engine.\nShe takes her time.",
            "position": 4,
            "depth": 5,
            "role": 1,
            "lorebook": "Ada's world",
            "title": "Engineer",
        })
    );
}

#[tokio::test]
async fn carries_a_position_number_taverne_knows_no_place_for() {
    let fixture = Fixture::new("personas-position");

    let (_, body) = get(fixture.app(), "/api/personas").await;

    assert_eq!(body["personas"][2]["position"], 42);
}

#[tokio::test]
async fn writes_a_persona_no_avatar_had_and_leaves_every_other_key() {
    let fixture = Fixture::new("personas-create");
    let before = fixture.text(&fixture.data().settings());

    let (status, body) = put(
        fixture.app(),
        "/api/personas/grace.png",
        json!({"name": "Grace", "description": "A compiler.", "position": 4, "depth": 3}),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["avatar"], "grace.png");
    assert_eq!(body["role"], 0, "a key the body left out takes its default");
    assert_eq!(body["title"], "");
    let settings = fixture.settings();
    assert_eq!(settings["power_user"]["personas"]["grace.png"], "Grace");
    assert_eq!(
        settings["power_user"]["persona_descriptions"]["grace.png"],
        json!({
            "description": "A compiler.",
            "position": 4,
            "depth": 3,
            "role": 0,
            "lorebook": "",
            "title": "",
        })
    );
    assert_eq!(
        settings["power_user"]["persona_descriptions"]["ada.png"]["connections"],
        json!([{"type": "character", "id": "d41d8cd98f00b204e9800998ecf8427e"}]),
        "a key of another persona changed"
    );
    assert!(
        before.len() < fixture.text(&fixture.data().settings()).len(),
        "the file shrank"
    );
}

#[tokio::test]
async fn changes_a_persona_and_keeps_the_keys_taverne_does_not_know() {
    let fixture = Fixture::new("personas-change");

    let (status, _) = put(
        fixture.app(),
        "/api/personas/ada.png",
        json!({
            "name": "Ada",
            "description": "Shorter now.",
            "position": 0,
            "depth": 2,
            "role": 0,
            "lorebook": "",
            "title": "",
        }),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    let described = &fixture.settings()["power_user"]["persona_descriptions"]["ada.png"];
    assert_eq!(described["description"], "Shorter now.");
    assert_eq!(described["position"], 0);
    assert_eq!(
        described["connections"],
        json!([{"type": "character", "id": "d41d8cd98f00b204e9800998ecf8427e"}]),
        "SillyTavern's own key went missing"
    );
    assert_eq!(
        fixture.settings()["power_user"]["personas"]["ada.png"],
        "Ada"
    );
}

#[tokio::test]
async fn refuses_an_avatar_no_file_could_be_named() {
    let fixture = Fixture::new("personas-name");

    let (status, body) = put(
        fixture.app(),
        "/api/personas/con.png",
        json!({"name": "Nowhere"}),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "bad_request");
    assert_eq!(
        fixture.settings()["power_user"]["personas"]
            .as_object()
            .expect("the personas")
            .len(),
        4
    );
}

#[tokio::test]
async fn deletes_a_persona_and_clears_the_default_it_was() {
    let fixture = Fixture::new("personas-delete");

    let (status, body) = delete(fixture.app(), "/api/personas/ada.png").await;

    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(body, serde_json::Value::Null);
    let settings = fixture.settings();
    assert!(settings["power_user"]["personas"]["ada.png"].is_null());
    assert!(settings["power_user"]["persona_descriptions"]["ada.png"].is_null());
    assert!(settings["power_user"]["default_persona"].is_null());
    assert_eq!(
        settings["power_user"]["personas"]
            .as_object()
            .expect("the personas")
            .keys()
            .collect::<Vec<_>>(),
        ["user-default.png", "はるか.png", "zoe.png"],
        "the other personas lost their order"
    );
}

#[tokio::test]
async fn deleting_a_persona_that_is_not_there_answers_not_found() {
    let fixture = Fixture::new("personas-delete-gone");

    let (status, body) = delete(fixture.app(), "/api/personas/gone.png").await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "not_found");
}

#[tokio::test]
async fn picks_the_default_persona_and_clears_it() {
    let fixture = Fixture::new("personas-default");

    let (status, _) = put(
        fixture.app(),
        "/api/personas/default",
        json!({"avatar": "zoe.png"}),
    )
    .await;

    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        fixture.settings()["power_user"]["default_persona"],
        "zoe.png"
    );

    let (status, _) = put(fixture.app(), "/api/personas/default", json!({})).await;

    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(fixture.settings()["power_user"]["default_persona"].is_null());
}

#[tokio::test]
async fn refuses_a_default_persona_the_settings_do_not_list() {
    let fixture = Fixture::new("personas-default-gone");

    let (status, body) = put(
        fixture.app(),
        "/api/personas/default",
        json!({"avatar": "gone.png"}),
    )
    .await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        fixture.settings()["power_user"]["default_persona"],
        "ada.png"
    );
    assert!(
        body["error"]["message"]
            .as_str()
            .expect("a message")
            .contains("gone.png")
    );
}

/// A persona written through the API is one the store reads back whole, which
/// is what SillyTavern reading the same file sees.
#[tokio::test]
async fn a_persona_written_through_the_api_reads_back_through_the_store() {
    let fixture = Fixture::new("personas-round-trip");

    put(
        fixture.app(),
        "/api/personas/grace.png",
        json!({
            "name": "Grace",
            "description": "A compiler.",
            "position": 4,
            "depth": 3,
            "role": 2,
            "lorebook": "Ada's world",
            "title": "Admiral",
        }),
    )
    .await;

    let settings = Settings::read(&fixture.data()).expect("the settings parse");
    let found = personas::by_avatar(&settings, "grace.png").expect("the persona");
    assert_eq!(found.name, "Grace");
    assert_eq!(found.position, personas::Position::AtDepth);
    assert_eq!(found.depth, 3);
    assert_eq!(found.role, personas::Role::Assistant);
    assert_eq!(found.lorebook, "Ada's world");
    assert_eq!(found.title, "Admiral");
}

#[tokio::test]
async fn uploads_a_persona_picture_whole_and_cropped() {
    let fixture = Fixture::new("personas-picture");
    let path = "/api/personas/user.png/picture";
    let source = picture(300, 200, [40, 40, 200]);

    let (whole, _, _) = send(fixture.app(), "PUT", path, "image/png", source.clone()).await;
    let (status, headers, first) = fetch(fixture.app(), path).await;
    send(
        fixture.app(),
        "PUT",
        &format!("{path}?x=50&y=0&width=120&height=180&resize=true"),
        "image/png",
        source.clone(),
    )
    .await;
    let (_, _, cropped) = fetch(fixture.app(), path).await;
    let (_, listed) = get(fixture.app(), "/api/personas/pictures").await;
    let (unnamed, _, _) = send(
        fixture.app(),
        "PUT",
        "/api/personas/user/picture",
        "image/png",
        source,
    )
    .await;

    assert_eq!(whole, StatusCode::NO_CONTENT);
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "image/png");
    assert_eq!(size(&first), (300, 200));
    assert_eq!(size(&cropped), (512, 768));
    assert_eq!(listed, json!(["user.png"]));
    assert_eq!(unnamed, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn keeps_a_persona_thumbnail_until_the_picture_changes() {
    let fixture = Fixture::new("personas-thumbnail");
    let path = "/api/personas/user.png/picture";
    let thumbnail = "/api/personas/user.png/thumbnail";
    let kept = named(&fixture.data(), Kind::ThumbnailsPersona, "user.png");
    send(
        fixture.app(),
        "PUT",
        path,
        "image/png",
        picture(200, 200, [1, 2, 3]),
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
        picture(200, 200, [250, 2, 3]),
    )
    .await;
    let (_, _, remade) = fetch(fixture.app(), thumbnail).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "image/jpeg");
    assert_eq!(size(&first), (96, 144));
    assert_eq!(&cached[..], b"kept bytes");
    assert_eq!(size(&remade), (96, 144));
    assert_eq!(
        fs::read(&kept).expect("a thumbnail is kept"),
        remade.to_vec()
    );
}

#[tokio::test]
async fn deletes_a_persona_picture_and_its_thumbnail() {
    let fixture = Fixture::new("personas-picture-delete");
    let path = "/api/personas/user.png/picture";
    let kept = named(&fixture.data(), Kind::ThumbnailsPersona, "user.png");
    send(
        fixture.app(),
        "PUT",
        path,
        "image/png",
        picture(50, 50, [0, 0, 0]),
    )
    .await;
    fetch(fixture.app(), "/api/personas/user.png/thumbnail").await;

    let (gone, _) = delete(fixture.app(), path).await;
    let (again, _) = delete(fixture.app(), path).await;
    let (missing, _, _) = fetch(fixture.app(), "/api/personas/user.png/thumbnail").await;

    assert_eq!(gone, StatusCode::NO_CONTENT);
    assert!(!kept.exists());
    assert_eq!(again, StatusCode::NOT_FOUND);
    assert_eq!(missing, StatusCode::NOT_FOUND);
}

#[test]
fn the_document_describes_the_persona_picture_routes() {
    let described: serde_json::Value = serde_json::from_str(document()).expect("JSON");
    let paths = &described["paths"];
    for (path, method) in [
        ("/api/personas/pictures", "get"),
        ("/api/personas/{avatar}/picture", "get"),
        ("/api/personas/{avatar}/picture", "put"),
        ("/api/personas/{avatar}/picture", "delete"),
        ("/api/personas/{avatar}/thumbnail", "get"),
    ] {
        assert!(
            paths[path][method].is_object(),
            "{method} {path} is undocumented"
        );
    }
}
