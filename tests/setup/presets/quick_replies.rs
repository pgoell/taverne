use axum::http::StatusCode;
use serde_json::{Value, json};
use taverne::store::data_dir::Kind;

use crate::{CARD, CHAT_NAME, Fixture, delete, get, named, put};

/// A set SillyTavern wrote that carries every key its own save writes, the
/// fixture the round-trip test of the format reads.
const EVERY_FIELD: &str = include_str!("../../quick_replies/Every Field.json");

const LIST: &str = "/api/quick-replies/sets";
const SET: &str = "/api/quick-replies/sets/Every%20Field";
const SETTINGS: &str = "/api/quick-replies/settings";

/// The set as SillyTavern's own save wrote it. The file in the repository ends
/// in a newline that `JSON.stringify(set, null, 4)` does not write.
fn wrote() -> &'static str {
    EVERY_FIELD
        .strip_suffix('\n')
        .expect("the fixture ends in a newline")
}

/// A fixture with that set in its `QuickReplies` folder.
fn with_set(label: &str) -> Fixture {
    let fixture = Fixture::new(label);
    let data = fixture.data();
    let path = named(&data, Kind::QuickReplies, "Every Field.json");
    data.write(&path, &mut wrote().as_bytes())
        .expect("the set is written");
    fixture
}

#[tokio::test]
async fn lists_the_quick_reply_sets() {
    let fixture = with_set("qr-list");

    let (status, body) = get(fixture.app(), LIST).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({"names": ["Every Field"]}));
}

#[tokio::test]
async fn reads_a_set_with_every_key_in_the_order_the_file_has_them() {
    let fixture = with_set("qr-read");

    let (status, body) = get(fixture.app(), SET).await;

    assert_eq!(status, StatusCode::OK);
    let stored: Value = serde_json::from_str(EVERY_FIELD).expect("the fixture is JSON");
    assert_eq!(body, stored);
    let keys: Vec<&String> = body.as_object().expect("an object").keys().collect();
    assert_eq!(keys[0], "version", "the keys were reordered");
    assert_eq!(keys[8], "idIndex", "the keys were reordered");
}

#[tokio::test]
async fn reading_a_set_that_is_not_there_answers_not_found() {
    let fixture = with_set("qr-read-gone");

    let (status, body) = get(fixture.app(), "/api/quick-replies/sets/Gone").await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "not_found");
}

/// A set read through the API and sent straight back lands as the same file,
/// byte for byte, so SillyTavern reading it sees no change of taverne's
/// making.
#[tokio::test]
async fn a_set_sent_back_unchanged_lands_as_the_same_file() {
    let fixture = with_set("qr-round-trip");
    let (_, body) = get(fixture.app(), SET).await;

    let (status, _) = put(fixture.app(), "/api/quick-replies/sets/Copy", body).await;

    assert_eq!(status, StatusCode::NO_CONTENT);
    let written = fixture.text(&named(&fixture.data(), Kind::QuickReplies, "Copy.json"));
    assert_eq!(written, wrote().replacen("\"Every Field\"", "\"Copy\"", 1));
}

#[tokio::test]
async fn refuses_a_set_that_is_no_json_object() {
    let fixture = with_set("qr-shape");

    let (status, body) = put(fixture.app(), SET, json!([1, 2])).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "bad_request");
    assert_eq!(
        fixture.text(&named(
            &fixture.data(),
            Kind::QuickReplies,
            "Every Field.json"
        )),
        wrote(),
        "a refused write still changed the file"
    );
}

#[tokio::test]
async fn moves_a_set_to_another_name_and_refuses_one_that_is_taken() {
    let fixture = with_set("qr-rename");

    let (status, _) = put(
        fixture.app(),
        "/api/quick-replies/sets/Every%20Field/name",
        json!({"name": "Moved"}),
    )
    .await;

    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, body) = get(fixture.app(), LIST).await;
    assert_eq!(body["names"], json!(["Moved"]));
    assert_eq!(
        fixture.text(&named(&fixture.data(), Kind::QuickReplies, "Moved.json")),
        wrote().replacen("\"Every Field\"", "\"Moved\"", 1),
        "the set changed as it moved, or kept its old name"
    );

    put(
        fixture.app(),
        "/api/quick-replies/sets/Copy",
        json!({"version": 2, "name": "Copy"}),
    )
    .await;
    let (status, body) = put(
        fixture.app(),
        "/api/quick-replies/sets/Copy/name",
        json!({"name": "Moved"}),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "bad_request");
}

#[tokio::test]
async fn deletes_a_set() {
    let fixture = with_set("qr-delete");

    let (status, _) = delete(fixture.app(), SET).await;

    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, body) = get(fixture.app(), LIST).await;
    assert_eq!(body["names"], json!([]));

    let (status, _) = delete(fixture.app(), SET).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// A data folder SillyTavern never turned the bar on in has no `quickReplyV2`
/// at all, and reads as what a `new QuickReplySettings()` holds.
#[tokio::test]
async fn reads_the_settings_of_a_folder_that_has_none() {
    let fixture = with_set("qr-settings-fresh");

    let (status, body) = get(fixture.app(), SETTINGS).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({
            "switches": {
                "is_enabled": false,
                "is_combined": false,
                "is_popout": false,
                "show_popout_button": true,
            },
            "sets": [],
        })
    );
}

#[tokio::test]
async fn writes_the_switches_and_the_set_list_every_chat_shows() {
    let fixture = with_set("qr-settings-write");

    let (status, _) = put(
        fixture.app(),
        "/api/quick-replies/settings/switches",
        json!({
            "is_enabled": true,
            "is_combined": true,
            "is_popout": false,
            "show_popout_button": false,
        }),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (status, _) = put(
        fixture.app(),
        "/api/quick-replies/settings/sets",
        json!({"sets": [
            {"set": "Every Field", "is_visible": true},
            {"set": "Gone", "is_visible": false},
        ]}),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let settings = fixture.settings();
    assert_eq!(
        settings["extension_settings"]["quickReplyV2"],
        json!({
            "isEnabled": true,
            "isCombined": true,
            "isPopout": false,
            "showPopoutButton": false,
            "config": {"setList": [
                {"set": "Every Field", "isVisible": true},
                {"set": "Gone", "isVisible": false},
            ]},
        }),
        "the settings are not the keys SillyTavern reads"
    );
    assert_eq!(
        settings["extension_settings"]["variables"]["global"]["mood"], "calm",
        "another extension's settings changed"
    );

    let (_, body) = get(fixture.app(), SETTINGS).await;
    assert_eq!(body["switches"]["is_enabled"], true);
    assert_eq!(body["sets"][1], json!({"set": "Gone", "is_visible": false}));
}

#[tokio::test]
async fn writes_a_characters_set_list_and_takes_it_out_when_it_shows_none() {
    let fixture = with_set("qr-character");
    let path = format!("/api/characters/{CARD}/quick-replies");

    let (status, body) = get(fixture.app(), &path).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({"sets": []}));

    let (status, _) = put(
        fixture.app(),
        &path,
        json!({"sets": [{"set": "Every Field", "is_visible": true}]}),
    )
    .await;

    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        fixture.settings()["extension_settings"]["quickReplyV2"]["characterConfigs"],
        json!({"Ada.png": {"setList": [{"set": "Every Field", "isVisible": true}]}}),
        "the character is not keyed by the card's file name"
    );
    let (_, body) = get(fixture.app(), &path).await;
    assert_eq!(body["sets"][0]["set"], "Every Field");

    let (status, _) = put(fixture.app(), &path, json!({"sets": []})).await;

    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        fixture.settings()["extension_settings"]["quickReplyV2"]["characterConfigs"],
        json!({}),
        "a character that shows no set kept an entry"
    );
}

#[tokio::test]
async fn writes_a_chats_set_list_into_its_own_metadata() {
    let fixture = with_set("qr-chat");
    let path = format!("/api/characters/{CARD}/chats/Ada%20-%202026/quick-replies");

    let (status, body) = get(fixture.app(), &path).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({"sets": []}));

    let (status, _) = put(
        fixture.app(),
        &path,
        json!({"sets": [{"set": "Every Field", "is_visible": false}]}),
    )
    .await;

    assert_eq!(status, StatusCode::NO_CONTENT);
    let header: Value = serde_json::from_str(
        fixture
            .text(&fixture.chat())
            .lines()
            .next()
            .expect("the chat has a header"),
    )
    .expect("the header is JSON");
    assert_eq!(
        header["chat_metadata"]["quickReply"],
        json!({"setList": [{"set": "Every Field", "isVisible": false}]}),
        "the list is not where SillyTavern reads a chat's own"
    );
    assert_eq!(
        header["chat_metadata"]["integrity"], "abc",
        "the chat lost the rest of its metadata"
    );

    let (_, body) = get(fixture.app(), &path).await;
    assert_eq!(
        body,
        json!({"sets": [{"set": "Every Field", "is_visible": false}]})
    );
    assert_eq!(CHAT_NAME, "Ada - 2026");
}

#[tokio::test]
async fn naming_a_chat_that_is_not_there_answers_not_found() {
    let fixture = with_set("qr-chat-gone");

    let (status, body) = get(
        fixture.app(),
        &format!("/api/characters/{CARD}/chats/Gone/quick-replies"),
    )
    .await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "not_found");
}

#[tokio::test]
async fn a_set_from_before_the_rewrite_reads_migrated() {
    let fixture = Fixture::new("qr-v1");
    let file = named(&fixture.data(), Kind::QuickReplies, "Old.json");
    std::fs::create_dir_all(file.parent().expect("a folder")).expect("the folder");
    std::fs::write(
        &file,
        json!({
            "name": "Old",
            "quickReplySlots": [{"mes": "/echo hi", "label": "Hi", "enabled": true}],
        })
        .to_string(),
    )
    .expect("the old set");

    let (status, body) = get(fixture.app(), "/api/quick-replies/sets/Old").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["version"], 2);
    assert_eq!(body["qrList"][0]["label"], "Hi");
    assert_eq!(body["qrList"][0]["message"], "/echo hi");
    assert!(body.get("quickReplySlots").is_none());
}
