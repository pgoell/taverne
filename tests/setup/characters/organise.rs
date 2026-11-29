use serde_json::{Value, json};
use taverne::api::app::document;

use crate::{CARD, Fixture, ask, delete, get};

async fn post(app: axum::Router, path: &str, sent: Value) -> (axum::http::StatusCode, Value) {
    ask(app, "POST", path, Some(sent)).await
}

async fn patch(app: axum::Router, path: &str, sent: Value) -> (axum::http::StatusCode, Value) {
    ask(app, "PATCH", path, Some(sent)).await
}

/// The settings with `tags` and `tag_map` taken out.
fn untouched(fixture: &Fixture) -> Value {
    let mut keys = fixture.settings();
    let keys = keys.as_object_mut().expect("an object");
    keys.shift_remove("tags");
    keys.shift_remove("tag_map");
    Value::Object(keys.clone())
}

/// A fixture with a second character, Bob, who is a favourite.
async fn with_bob(label: &str) -> Fixture {
    let fixture = Fixture::new(label);
    let (status, _) = post(fixture.app(), "/api/characters", json!({"name": "Bob"})).await;
    assert_eq!(status, 201);
    let (status, _) = patch(
        fixture.app(),
        "/api/characters/Bob",
        json!({"extensions": {"fav": true}}),
    )
    .await;
    assert_eq!(status, 200);
    fixture
}

async fn stems(fixture: &Fixture, query: &str) -> Vec<String> {
    let (status, listed) = get(fixture.app(), &format!("/api/characters{query}")).await;
    assert_eq!(status, 200, "{listed}");
    listed["characters"]
        .as_array()
        .expect("a list")
        .iter()
        .map(|entry| entry["stem"].as_str().expect("a stem").to_owned())
        .collect()
}

#[tokio::test]
async fn tags_are_made_changed_and_listed_without_disturbing_other_settings() {
    let fixture = Fixture::new("tags-crud");
    let before = untouched(&fixture);

    let (status, made) = post(fixture.app(), "/api/tags", json!({"name": "Sci-Fi"})).await;
    assert_eq!(status, 201);
    assert_eq!(made["name"], "Sci-Fi");
    assert_eq!(made["folder"], "none");
    let id = made["id"].as_str().expect("an id").to_owned();

    let (status, again) = post(fixture.app(), "/api/tags", json!({"name": "sci-fi"})).await;
    assert_eq!(status, 200);
    assert_eq!(again["id"], id.as_str());

    let (status, changed) = patch(
        fixture.app(),
        &format!("/api/tags/{id}"),
        json!({"folder": "closed", "color": "#00ff00"}),
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(changed["folder"], "closed");
    assert_eq!(changed["color"], "#00ff00");

    let (status, listed) = get(fixture.app(), "/api/tags").await;
    assert_eq!(status, 200);
    let names: Vec<&str> = listed
        .as_array()
        .expect("a list")
        .iter()
        .map(|tag| tag["name"].as_str().expect("a name"))
        .collect();
    assert_eq!(names, ["Fantasy", "日本語", "Sci-Fi"]);
    assert_eq!(
        listed[0]["groups"],
        json!(["d41d8cd98f00b204e9800998ecf8427e"])
    );
    assert_eq!(untouched(&fixture), before);

    let (status, failed) = patch(fixture.app(), "/api/tags/nope", json!({})).await;
    assert_eq!(status, 404);
    assert_eq!(failed["error"]["code"], "not_found");
    let (status, _) = post(fixture.app(), "/api/tags", json!({"name": "  "})).await;
    assert_eq!(status, 400);
}

#[tokio::test]
async fn bulk_tagging_and_the_list_filters_and_sorts_by_tag_and_favourite() {
    let fixture = with_bob("tags-filter").await;
    let (status, tagged) = post(
        fixture.app(),
        "/api/tags/c21e/assign",
        json!({"characters": [CARD, "Bob"], "groups": ["g1"]}),
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(tagged["characters"], json!([CARD, "Bob"]));
    assert_eq!(tagged["groups"], json!(["g1"]));
    let (status, _) = post(
        fixture.app(),
        "/api/tags/c21e/unassign",
        json!({"characters": [CARD]}),
    )
    .await;
    assert_eq!(status, 200);

    let (_, listed) = get(fixture.app(), "/api/characters").await;
    assert_eq!(listed["characters"][0]["fav"], false);
    assert_eq!(listed["characters"][1]["fav"], true);
    assert_eq!(listed["characters"][1]["tag_ids"], json!(["c21e"]));

    assert_eq!(stems(&fixture, "?tag_id=c21e").await, ["Bob"]);
    assert_eq!(stems(&fixture, "?favourite=true").await, ["Bob"]);
    assert_eq!(stems(&fixture, "?favourite=false").await, [CARD]);
    assert_eq!(stems(&fixture, "?sort=favourite").await, ["Bob", CARD]);
    assert_eq!(stems(&fixture, "?sort=name").await, [CARD, "Bob"]);

    let (status, _) = post(fixture.app(), "/api/tags/nope/assign", json!({})).await;
    assert_eq!(status, 404);
}

#[tokio::test]
async fn deleting_a_tag_merges_it_into_another_when_asked() {
    let fixture = Fixture::new("tags-delete");
    let (status, _) = delete(fixture.app(), "/api/tags/8f4b?merge_into=8f4b").await;
    assert_eq!(status, 400);
    let (status, _) = delete(fixture.app(), "/api/tags/8f4b?merge_into=c21e").await;
    assert_eq!(status, 204);
    assert_eq!(
        fixture.settings()["tag_map"],
        json!({"d41d8cd98f00b204e9800998ecf8427e": ["c21e"]})
    );
    let (status, _) = delete(fixture.app(), "/api/tags/8f4b").await;
    assert_eq!(status, 404);
}

#[tokio::test]
async fn a_renamed_character_keeps_its_tags_and_deleted_ones_lose_them() {
    let fixture = with_bob("tags-follow").await;
    post(
        fixture.app(),
        "/api/tags/c21e/assign",
        json!({"characters": [CARD, "Bob"]}),
    )
    .await;
    let (status, renamed) = post(
        fixture.app(),
        "/api/characters/Bob/rename",
        json!({"name": "Robert"}),
    )
    .await;
    assert_eq!(status, 200, "{renamed}");
    assert_eq!(fixture.settings()["tag_map"]["Robert.png"], json!(["c21e"]));

    let (status, _) = ask(
        fixture.app(),
        "DELETE",
        "/api/characters",
        Some(json!({"characters": ["Robert", "Nobody"]})),
    )
    .await;
    assert_eq!(status, 404);
    assert_eq!(stems(&fixture, "").await, [CARD, "Robert"]);

    let (status, _) = ask(
        fixture.app(),
        "DELETE",
        "/api/characters",
        Some(json!({"characters": [CARD, "Robert", CARD], "chats": true})),
    )
    .await;
    assert_eq!(status, 204);
    assert_eq!(stems(&fixture, "").await, Vec::<String>::new());
    assert_eq!(
        fixture.settings()["tag_map"],
        json!({"d41d8cd98f00b204e9800998ecf8427e": ["8f4b"]})
    );
    assert!(!fixture.chat().exists());
}

#[tokio::test]
async fn stats_are_worked_out_when_missing_and_on_request() {
    let fixture = Fixture::new("stats");
    let (status, stats) = get(fixture.app(), "/api/stats").await;
    assert_eq!(status, 200);
    let ada = &stats["characters"][CARD];
    assert_eq!(ada["non_user_word_count"], 3);
    assert_eq!(ada["non_user_msg_count"], 1);
    assert_eq!(ada["user_msg_count"], 0);
    assert_eq!(ada["date_first_chat"], 253_402_300_799_999_i64);
    assert!(fixture.data().stats().is_file());

    fixture
        .data()
        .write(
            &fixture.data().stats(),
            &mut r#"{"Ada.png":{"user_msg_count":9},"timestamp":1}"#.as_bytes(),
        )
        .expect("stats.json is written");
    let (_, kept) = get(fixture.app(), "/api/stats").await;
    assert_eq!(kept["characters"][CARD]["user_msg_count"], 9);
    assert_eq!(kept["timestamp"], 1);

    let (status, again) = post(fixture.app(), "/api/stats/recalculate", Value::Null).await;
    assert_eq!(status, 200);
    assert_eq!(again["characters"][CARD]["user_msg_count"], 0);
    assert!(again["timestamp"].as_i64().expect("a timestamp") > 1);
}

#[test]
fn the_routes_are_in_the_openapi_document() {
    let api: Value = serde_json::from_str(document()).expect("JSON");
    let paths = &api["paths"];
    for (path, method) in [
        ("/api/characters", "delete"),
        ("/api/tags", "get"),
        ("/api/tags", "post"),
        ("/api/tags/{id}", "patch"),
        ("/api/tags/{id}", "delete"),
        ("/api/tags/{id}/assign", "post"),
        ("/api/tags/{id}/unassign", "post"),
        ("/api/stats", "get"),
        ("/api/stats/recalculate", "post"),
    ] {
        assert!(
            paths[path][method].is_object(),
            "{method} {path} is missing"
        );
    }
}
