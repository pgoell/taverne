use axum::http::StatusCode;
use serde_json::{Value, json};
use taverne::store::index::vectors::{Item, Vectors};

use crate::chats::messages::attachments::upload;
use crate::chats::{BEA, bea, route, start};
use crate::{Fixture, ask, delete, get, put};

const SPACE: &str = "openrouter:fake/embed";

/// Uploads a file and answers its entry.
async fn uploaded(fixture: &Fixture, name: &str) -> Value {
    upload(
        fixture,
        &format!("/api/user/files?name={name}"),
        b"The sword was forged in a storm.",
    )
    .await
}

/// Puts one chunk of the file at `url` in the vector storage.
fn embedded(fixture: &Fixture, url: &str) {
    let item = Item {
        hash: 1,
        index: 0,
        text: "The sword".to_owned(),
    };
    Vectors::new(&fixture.data())
        .insert(SPACE, &format!("file:{url}"), &[(item, vec![1.0, 0.0])])
        .unwrap();
}

fn entry<'a>(listed: &'a Value, url: &str) -> &'a Value {
    listed
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["url"] == url)
        .unwrap_or_else(|| panic!("{url} is not in {listed}"))
}

fn chunks(fixture: &Fixture, url: &str) -> usize {
    Vectors::new(&fixture.data())
        .hashes(SPACE, &format!("file:{url}"))
        .unwrap()
        .len()
}

#[tokio::test]
async fn settings_read_at_their_defaults() {
    let fixture = Fixture::new("vectors-settings-defaults");

    let (status, settings) = get(fixture.app(), "/api/vectors/settings").await;

    assert_eq!(status, StatusCode::OK, "{settings}");
    assert_eq!(settings["source"], "transformers");
    assert_eq!(
        settings["openrouter_model"],
        "openai/text-embedding-3-large"
    );
    assert_eq!(settings["enabled_chats"], false);
    assert_eq!(settings["protect"], 5);
    assert_eq!(settings["overlap_percent_db"], 0);
}

#[tokio::test]
async fn the_answer_names_each_setting_the_schema_names() {
    let fixture = Fixture::new("vectors-settings-schema");
    let (_, settings) = get(fixture.app(), "/api/vectors/settings").await;
    let (_, document) = get(fixture.app(), "/api/openapi.json").await;

    let schema = &document["components"]["schemas"]["vectors.Settings"]["properties"];
    let mut named: Vec<&String> = schema.as_object().unwrap().keys().collect();
    let mut answered: Vec<&String> = settings.as_object().unwrap().keys().collect();
    named.sort();
    answered.sort();

    assert_eq!(answered, named);
}

#[tokio::test]
async fn a_change_keeps_the_settings_it_does_not_name() {
    let fixture = Fixture::new("vectors-settings-change");
    let mut held = fixture.settings();
    held["extension_settings"]["vectors"] = json!({"insert": 7, "include_wi": true});
    let data = fixture.data();
    data.write(&data.settings(), &mut held.to_string().as_bytes())
        .unwrap();

    let (status, settings) = put(
        fixture.app(),
        "/api/vectors/settings",
        json!({"source": "openai", "enabled_files": true}),
    )
    .await;

    assert_eq!(status, StatusCode::OK, "{settings}");
    assert_eq!(settings["source"], "openai");
    assert_eq!(settings["enabled_files"], true);
    assert_eq!(settings["insert"], 7);
    let stored = &fixture.settings()["extension_settings"]["vectors"];
    assert_eq!(
        stored,
        &json!({"insert": 7, "include_wi": true, "source": "openai", "enabled_files": true})
    );
}

#[tokio::test]
async fn a_change_naming_an_unknown_setting_is_refused() {
    let fixture = Fixture::new("vectors-settings-unknown");

    let (status, _) = put(
        fixture.app(),
        "/api/vectors/settings",
        json!({"sorce": "openai"}),
    )
    .await;

    assert!(status.is_client_error(), "{status}");
    assert!(
        fixture.settings()["extension_settings"]
            .get("vectors")
            .is_none()
    );
}

/// Adds a file to the Data Bank at `path`, lists it, switches it off and
/// deletes it.
async fn shelves_switches_and_deletes(fixture: &Fixture, path: &str) {
    let file = uploaded(fixture, "notes.txt").await;
    let url = file["url"].as_str().unwrap().to_owned();
    embedded(fixture, &url);

    let (status, added) = ask(fixture.app(), "POST", path, Some(file.clone())).await;
    assert_eq!(status, StatusCode::OK, "{added}");
    assert_eq!(entry(&added, &url)["disabled"], false, "{added}");

    let (status, _) = put(
        fixture.app(),
        "/api/data-bank/disabled",
        json!({"url": url, "disabled": true}),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, listed) = get(fixture.app(), path).await;
    assert_eq!(entry(&listed, &url)["disabled"], true, "{listed}");
    deletes(fixture, path, &url).await;
}

/// Deletes the file at `url` from the Data Bank at `path`, and checks the
/// file, its switch and its chunks are gone after.
async fn deletes(fixture: &Fixture, path: &str, url: &str) {
    let (status, _) = delete(fixture.app(), &format!("{path}?url={url}")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, listed) = get(fixture.app(), path).await;
    assert!(!listed.to_string().contains(url), "{listed}");
    let disabled = &fixture.settings()["extension_settings"]["disabled_attachments"];
    assert_eq!(disabled, &json!([]));
    let (status, _) = get(fixture.app(), &format!("/api{url}")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(chunks(fixture, url), 0);

    let (status, _) = delete(fixture.app(), &format!("{path}?url={url}")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_global_data_bank_shelves_switches_and_deletes_a_file() {
    let fixture = Fixture::new("data-bank-global");

    shelves_switches_and_deletes(&fixture, "/api/data-bank").await;

    let stored = &fixture.settings()["extension_settings"]["attachments"];
    assert_eq!(stored, &json!([]));
}

#[tokio::test]
async fn a_characters_data_bank_is_kept_under_its_avatar() {
    let fixture = Fixture::new("data-bank-character");
    bea(&fixture);
    let path = format!("/api/characters/{BEA}/data-bank");
    let file = uploaded(&fixture, "bea.txt").await;

    let (status, _) = ask(fixture.app(), "POST", &path, Some(file.clone())).await;

    assert_eq!(status, StatusCode::OK);
    let stored = &fixture.settings()["extension_settings"]["character_attachments"];
    assert_eq!(stored[format!("{BEA}.png")][0]["url"], file["url"]);
    shelves_switches_and_deletes(&fixture, &path).await;
}

#[tokio::test]
async fn a_chats_data_bank_is_kept_in_its_metadata() {
    let fixture = Fixture::new("data-bank-chat");
    bea(&fixture);
    let (chat, _) = start(&fixture, BEA, json!({})).await;
    let path = route(BEA, &chat, "/data-bank");
    let file = uploaded(&fixture, "chat.txt").await;

    let (status, listed) = ask(fixture.app(), "POST", &path, Some(file.clone())).await;

    assert_eq!(status, StatusCode::OK, "{listed}");
    let (_, metadata) = get(fixture.app(), &route(BEA, &chat, "")).await;
    assert!(metadata.to_string().contains(file["url"].as_str().unwrap()));
    let (status, _) = delete(
        fixture.app(),
        &format!("{path}?url={}", file["url"].as_str().unwrap()),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    shelves_switches_and_deletes(&fixture, &path).await;
}

#[tokio::test]
async fn a_file_not_uploaded_is_refused() {
    let fixture = Fixture::new("data-bank-missing");

    let (status, _) = ask(
        fixture.app(),
        "POST",
        "/api/data-bank",
        Some(json!({"url": "/user/files/nothing.txt", "name": "nothing.txt"})),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_card_that_is_not_there_has_no_data_bank() {
    let fixture = Fixture::new("data-bank-no-card");

    let (status, _) = get(fixture.app(), "/api/characters/Nobody/data-bank").await;

    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn files_added_to_and_taken_from_a_chat_at_once_all_count() {
    let fixture = Fixture::new("data-bank-at-once");
    bea(&fixture);
    let (chat, _) = start(&fixture, BEA, json!({})).await;
    let path = route(BEA, &chat, "/data-bank");
    let mut files = Vec::new();
    for turn in 0..16 {
        files.push(uploaded(&fixture, &format!("file-{turn}.txt")).await);
    }
    let (leaving, staying) = files.split_at(8);
    for file in leaving {
        ask(fixture.app(), "POST", &path, Some(file.clone())).await;
    }

    let app = fixture.app();
    let mut asked = tokio::task::JoinSet::new();
    for (gone, added) in leaving.iter().zip(staying) {
        let gone = format!("{path}?url={}", gone["url"].as_str().unwrap());
        let (deleting, adding) = (app.clone(), app.clone());
        let (path, added) = (path.clone(), added.clone());
        asked.spawn(async move { ask(adding, "POST", &path, Some(added)).await.0 });
        asked.spawn(async move { delete(deleting, &gone).await.0 });
    }
    for status in asked.join_all().await {
        assert!(status.is_success(), "{status}");
    }

    let (_, listed) = get(fixture.app(), &path).await;
    let mut held: Vec<&str> = urls(listed.as_array().unwrap());
    let mut wanted: Vec<&str> = urls(staying);
    held.sort_unstable();
    wanted.sort_unstable();
    assert_eq!(held, wanted);
}

fn urls(entries: &[Value]) -> Vec<&str> {
    entries
        .iter()
        .map(|entry| entry["url"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn removing_a_missing_data_bank_file_from_an_empty_chat_returns_404() {
    let fixture = Fixture::new("empty-chat-data-bank");
    fixture.put(&fixture.chat(), "");
    let path = route(
        crate::CARD,
        crate::CHAT_NAME,
        "/data-bank?url=/user/files/missing.txt",
    );

    let (status, body) = delete(fixture.app(), &path).await;

    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(fixture.text(&fixture.chat()), "");
}
