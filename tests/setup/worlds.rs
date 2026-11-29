use axum::http::StatusCode;
use serde_json::json;
use taverne::prompt::world_info::book::{Group, Place};
use taverne::store::characters::Characters;
use taverne::store::data_dir::Kind;
use taverne::store::worlds::Worlds;

use crate::{CARD, Fixture, LOREBOOK, get, named, put};

#[tokio::test]
async fn lists_the_lorebooks_with_the_ones_picked_for_every_chat() {
    let fixture = Fixture::new("worlds-list");

    let (status, body) = get(fixture.app(), "/api/worlds").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({"names": ["Lorebook"], "global": ["Lorebook"]}));
}

#[tokio::test]
async fn reads_a_lorebook_as_its_file_holds_it() {
    let fixture = Fixture::new("worlds-read");

    let (status, body) = get(fixture.app(), "/api/worlds/Lorebook").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["entries"]["0"]["comment"], "The engine");
    assert_eq!(body["entries"]["0"]["key"], json!(["engine"]));
}

#[tokio::test]
async fn reading_a_lorebook_that_is_not_there_answers_not_found() {
    let fixture = Fixture::new("worlds-read-gone");

    let (status, body) = get(fixture.app(), "/api/worlds/Gone").await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "not_found");
}

/// A lorebook read through the API and sent straight back lands as the same
/// file, with the bytes SillyTavern's own save writes.
#[tokio::test]
async fn a_lorebook_sent_back_unchanged_lands_as_the_same_file() {
    let fixture = Fixture::new("worlds-round-trip");
    let (_, body) = get(fixture.app(), "/api/worlds/Lorebook").await;

    let (status, _) = put(fixture.app(), "/api/worlds/Copy", body).await;

    assert_eq!(status, StatusCode::NO_CONTENT);
    let written = fixture.text(&named(&fixture.data(), Kind::Worlds, "Copy.json"));
    assert_eq!(written, LOREBOOK);
}

/// A lorebook written through the API is one the world info loader reads back
/// as the entries it holds, which is what the prompt is built from.
#[tokio::test]
async fn a_lorebook_written_through_the_api_loads_as_a_book() {
    let fixture = Fixture::new("worlds-loads");

    let (status, _) = put(
        fixture.app(),
        "/api/worlds/Written",
        json!({"entries": {"7": {
            "uid": 7,
            "key": ["hall"],
            "comment": "The hall",
            "content": "A long hall.",
            "position": 4,
            "depth": 3,
            "role": 1,
            "order": 50,
        }}}),
    )
    .await;

    assert_eq!(status, StatusCode::NO_CONTENT);
    let data = fixture.data();
    let book = Worlds::new(&data)
        .load("Written", Group::Global)
        .expect("the lorebook loads");
    assert_eq!(book.entries.len(), 1);
    let entry = &book.entries[0];
    assert_eq!(entry.uid, 7);
    assert_eq!(entry.keys, ["hall"]);
    assert_eq!(entry.title, "The hall");
    assert_eq!(entry.content, "A long hall.");
    assert_eq!(entry.order, 50);
    assert_eq!(
        entry.place,
        Place::AtDepth {
            depth: 3,
            role: taverne::prompt::world_info::book::Role::User,
        }
    );
}

#[tokio::test]
async fn refuses_a_lorebook_that_is_no_world_file() {
    let fixture = Fixture::new("worlds-shape");

    let (status, body) = put(
        fixture.app(),
        "/api/worlds/Lorebook",
        json!({"entries": [{"uid": 0}]}),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "bad_request");
    assert_eq!(
        fixture.text(&named(&fixture.data(), Kind::Worlds, "Lorebook.json")),
        LOREBOOK
    );
}

#[tokio::test]
async fn picks_the_lorebooks_every_chat_draws_on() {
    let fixture = Fixture::new("worlds-global");

    let (status, _) = put(
        fixture.app(),
        "/api/worlds/global",
        json!({"names": ["Lorebook", "Written"]}),
    )
    .await;

    assert_eq!(status, StatusCode::NO_CONTENT);
    let settings = fixture.settings();
    assert_eq!(
        settings["world_info"]["globalSelect"],
        json!(["Lorebook", "Written"])
    );
    assert_eq!(
        settings["world_info"]["budget"], 25,
        "a key beside the selection changed"
    );

    let (status, _) = put(fixture.app(), "/api/worlds/global", json!({"names": []})).await;

    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(fixture.settings()["world_info"]["globalSelect"], json!([]));
}

#[tokio::test]
async fn links_a_lorebook_to_a_card_and_leaves_the_card_whole() {
    let fixture = Fixture::new("worlds-card");
    let path = format!("/api/characters/{CARD}/world");

    let (status, _) = put(fixture.app(), &path, json!({"name": "Lorebook"})).await;

    assert_eq!(status, StatusCode::NO_CONTENT);
    let data = fixture.data();
    let found = Characters::new(data)
        .read(CARD)
        .expect("the card is still readable");
    assert_eq!(found.card.extensions.world, "Lorebook");
    assert_eq!(found.card.name, CARD);
    assert!(
        found.card.unknown.contains_key("create_date"),
        "the card lost a key SillyTavern wrote"
    );

    let (status, _) = put(fixture.app(), &path, json!({})).await;

    assert_eq!(status, StatusCode::NO_CONTENT);
    let data = fixture.data();
    let cleared = Characters::new(data).read(CARD).expect("the card");
    assert_eq!(cleared.card.extensions.world, "");
}

#[tokio::test]
async fn linking_a_card_that_is_not_there_answers_not_found() {
    let fixture = Fixture::new("worlds-card-gone");

    let (status, body) = put(
        fixture.app(),
        "/api/characters/Nobody/world",
        json!({"name": "Lorebook"}),
    )
    .await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "not_found");
}
