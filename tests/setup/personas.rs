use axum::http::StatusCode;
use serde_json::json;
use taverne::store::settings::file::Settings;
use taverne::store::settings::personas;

use crate::{Fixture, delete, get, put};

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
