use axum::http::StatusCode;
use serde_json::json;
use taverne::prompt::world_info::book::{Group, Place};
use taverne::store::characters::Characters;
use taverne::store::data_dir::Kind;
use taverne::store::worlds::Worlds;

use crate::{CARD, Fixture, LOREBOOK, get, named, put};

mod reply;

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
        settings["world_info_settings"]["world_info"]["globalSelect"],
        json!(["Lorebook", "Written"])
    );
    assert_eq!(
        settings["world_info"]["budget"], 25,
        "a key beside the selection changed"
    );

    let (status, _) = put(fixture.app(), "/api/worlds/global", json!({"names": []})).await;

    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        fixture.settings()["world_info_settings"]["world_info"]["globalSelect"],
        json!([])
    );
}

#[tokio::test]
async fn lists_global_lorebooks_from_sillytavern_world_info_settings() {
    let fixture = Fixture::new("worlds-global-st");
    let mut settings = fixture.settings();
    settings.as_object_mut().unwrap().remove("world_info");
    settings["world_info_settings"] = json!({
        "world_info": { "globalSelect": ["Lorebook"] }
    });
    std::fs::write(
        fixture.data().settings(),
        serde_json::to_string_pretty(&settings).unwrap(),
    )
    .unwrap();

    let (status, body) = get(fixture.app(), "/api/worlds").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({"names": ["Lorebook"], "global": ["Lorebook"]}));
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

#[tokio::test]
async fn renames_and_deletes_a_lorebook_updating_settings_references() {
    let fixture = Fixture::new("worlds-rename-delete");
    let (_, _) = put(
        fixture.app(),
        "/api/worlds/global",
        json!({"names": ["Lorebook"]}),
    )
    .await;
    let (status, _) = put(
        fixture.app(),
        &format!("/api/characters/{CARD}/worlds"),
        json!({"names": ["Lorebook"]}),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (status, renamed) = crate::ask(
        fixture.app(),
        "POST",
        "/api/worlds/Lorebook/rename",
        Some(json!({"name": "Atlas"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{renamed}");
    assert_eq!(renamed, json!({"name": "Atlas"}));

    let (_, listed) = get(fixture.app(), "/api/worlds").await;
    assert_eq!(listed, json!({"names": ["Atlas"], "global": ["Atlas"]}));
    let (_, extra) = get(fixture.app(), &format!("/api/characters/{CARD}/worlds")).await;
    assert_eq!(extra, json!({"names": ["Atlas"]}));

    let (status, _) = crate::ask(fixture.app(), "DELETE", "/api/worlds/Atlas", None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (_, listed) = get(fixture.app(), "/api/worlds").await;
    assert_eq!(listed, json!({"names": [], "global": []}));
    let (_, extra) = get(fixture.app(), &format!("/api/characters/{CARD}/worlds")).await;
    assert_eq!(extra, json!({"names": []}));
}

#[tokio::test]
async fn reads_and_writes_global_world_info_settings() {
    let fixture = Fixture::new("worlds-settings");

    let (status, _) = put(
        fixture.app(),
        "/api/worlds/settings",
        json!({
            "scan_depth": 6,
            "budget_percent": 30,
            "budget_cap": 1500,
            "include_names": false,
            "recursive": true,
            "max_recursion_steps": 4,
            "min_activations": 2,
            "min_activations_depth_max": 10,
            "case_sensitive": true,
            "match_whole_words": true,
            "use_group_scoring": true,
            "character_strategy": 2
        }),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (status, body) = get(fixture.app(), "/api/worlds/settings").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["scan_depth"], 6);
    assert_eq!(body["budget_percent"], 30);
    assert_eq!(body["budget_cap"], 1500);
    assert_eq!(body["include_names"], false);
    assert_eq!(body["recursive"], true);
    assert_eq!(body["max_recursion_steps"], 4);
    assert_eq!(body["min_activations"], 2);
    assert_eq!(body["min_activations_depth_max"], 10);
    assert_eq!(body["case_sensitive"], true);
    assert_eq!(body["match_whole_words"], true);
    assert_eq!(body["use_group_scoring"], true);
    assert_eq!(body["character_strategy"], 2);

    let raw = fixture.settings();
    assert_eq!(raw["world_info_settings"]["world_info_depth"], 6);
    assert_eq!(
        raw["world_info_settings"]["world_info_character_strategy"],
        2
    );
}

#[tokio::test]
async fn saves_lists_and_renames_a_lorebook_with_a_long_name() {
    let names = [
        "a".repeat(240),
        "a".repeat(249),
        "a".repeat(300),
        "\u{1f409}".repeat(75),
    ];
    for name in names {
        let fixture = Fixture::new("worlds-long");
        let data = fixture.data();
        let worlds = Worlds::new(&data);
        worlds
            .delete("Lorebook")
            .expect("the fixture's lorebook goes");
        let stored = json!({"entries": {}});

        worlds
            .save(&name, &stored)
            .unwrap_or_else(|error| panic!("{} bytes: {error}", name.len()));

        let listed = worlds.names().expect("the names");
        assert_eq!(listed, [worlds.file_name(&name).expect("a stem")]);
        assert_eq!(worlds.stored(&name).expect("the lorebook"), stored);
        assert_eq!(worlds.stored(&listed[0]).expect("the lorebook"), stored);

        worlds.rename(&name, "Short").expect("a shorter name");
        let back = worlds.rename("Short", &name).expect("a long name");
        assert_eq!(back, listed[0]);
        assert_eq!(worlds.names().expect("the names"), listed);
    }
}

#[tokio::test]
async fn deleting_or_renaming_a_lorebook_that_is_not_there_answers_not_found() {
    let fixture = Fixture::new("worlds-gone");

    let (deleted, _) = crate::delete(fixture.app(), "/api/worlds/Gone").await;
    let (renamed, _) = crate::ask(
        fixture.app(),
        "POST",
        "/api/worlds/Gone/rename",
        Some(json!({"name": "Atlas"})),
    )
    .await;

    assert_eq!(deleted, StatusCode::NOT_FOUND);
    assert_eq!(renamed, StatusCode::NOT_FOUND);
}
