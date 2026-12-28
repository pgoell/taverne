mod quick_replies;

use axum::http::StatusCode;
use serde_json::{Map, Value, json};
use taverne::store::data_dir::Kind;
use taverne::store::presets::chat_completion::{ORDER_CHARACTER, Preset};
use taverne::store::presets::folder::Folder;

use crate::{Fixture, ask, delete, get, named, preset, put};

const LIST: &str = "/api/presets/chat-completion";
const DEFAULT: &str = "/api/presets/chat-completion/Default";

fn read_preset(fixture: &Fixture, name: &str) -> Preset {
    let data = fixture.data();
    let fields = Folder::new(&data, Kind::OpenAiSettings)
        .read(name)
        .expect("the preset is there");
    Preset::from_fields(&fields)
}

#[tokio::test]
async fn lists_the_presets_with_the_selected_one() {
    let fixture = Fixture::new("presets-list");

    let (status, body) = get(fixture.app(), LIST).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({"names": ["Default"], "active": "Default"}));
}

#[tokio::test]
async fn reads_a_preset_with_every_key_in_the_order_the_file_has_them() {
    let fixture = Fixture::new("presets-read");

    let (status, body) = get(fixture.app(), DEFAULT).await;

    assert_eq!(status, StatusCode::OK);
    let shipped: Value = serde_json::from_str(preset()).expect("the fixture is JSON");
    assert_eq!(body, shipped);
    let keys: Vec<&String> = body.as_object().expect("an object").keys().collect();
    assert_eq!(keys[0], "chat_completion_source", "the keys were reordered");
}

#[tokio::test]
async fn reading_a_preset_that_is_not_there_answers_not_found() {
    let fixture = Fixture::new("presets-read-gone");

    let (status, body) = get(fixture.app(), "/api/presets/chat-completion/Gone").await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "not_found");
}

/// A preset read through the API and sent straight back lands as the same
/// file, byte for byte, so SillyTavern reading it sees no change of taverne's
/// making.
#[tokio::test]
async fn a_preset_sent_back_unchanged_lands_as_the_same_file() {
    let fixture = Fixture::new("presets-round-trip");
    let (_, body) = get(fixture.app(), DEFAULT).await;

    let (status, _) = put(fixture.app(), "/api/presets/chat-completion/Copy", body).await;

    assert_eq!(status, StatusCode::NO_CONTENT);
    let written = fixture.text(&named(&fixture.data(), Kind::OpenAiSettings, "Copy.json"));
    assert_eq!(written, preset());
}

#[tokio::test]
async fn refuses_a_preset_that_is_no_json_object() {
    let fixture = Fixture::new("presets-shape");

    let (status, body) = put(fixture.app(), DEFAULT, json!([1, 2])).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "bad_request");
    assert_eq!(
        fixture.text(&named(
            &fixture.data(),
            Kind::OpenAiSettings,
            "Default.json"
        )),
        preset()
    );
}

#[tokio::test]
async fn deletes_a_preset() {
    let fixture = Fixture::new("presets-delete");

    let (status, _) = delete(fixture.app(), DEFAULT).await;

    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, body) = get(fixture.app(), LIST).await;
    assert_eq!(body["names"], json!([]));

    let (status, _) = delete(fixture.app(), DEFAULT).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn selects_a_preset_and_refuses_one_that_is_not_there() {
    let fixture = Fixture::new("presets-active");
    let data = fixture.data();
    Folder::new(&data, Kind::OpenAiSettings)
        .save("Other", &Map::new())
        .expect("a second preset");

    let (status, _) = put(
        fixture.app(),
        "/api/presets/chat-completion/active",
        json!({"name": "Other"}),
    )
    .await;

    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        fixture.settings()["oai_settings"]["preset_settings_openai"],
        "Other"
    );

    let (status, _) = put(
        fixture.app(),
        "/api/presets/chat-completion/active",
        json!({"name": "Gone"}),
    )
    .await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        fixture.settings()["oai_settings"]["preset_settings_openai"],
        "Other",
        "a refused selection still changed the settings"
    );
}

#[tokio::test]
async fn changes_one_prompt_and_leaves_the_others() {
    let fixture = Fixture::new("presets-prompt");

    let (status, _) = put(
        fixture.app(),
        "/api/presets/chat-completion/Default/prompts/main",
        json!({
            "name": "Main Prompt",
            "role": "system",
            "content": "Answer as {{char}}.",
            "injection_position": 1,
            "injection_depth": 2,
            "injection_order": 50,
        }),
    )
    .await;

    assert_eq!(status, StatusCode::NO_CONTENT);
    let preset = read_preset(&fixture, "Default");
    let main = preset.prompt("main").expect("the main prompt");
    assert_eq!(main.content, "Answer as {{char}}.");
    assert_eq!(main.injection_position, 1);
    assert_eq!(main.injection_depth, 2);
    assert_eq!(main.injection_order, 50);
    assert!(main.system_prompt, "a key the body does not carry changed");
    assert_eq!(
        preset.prompt("nsfw").expect("the nsfw prompt").name,
        "Auxiliary Prompt"
    );
    assert_eq!(
        preset.prompts.len(),
        12,
        "the prompts were added to or dropped"
    );
}

#[tokio::test]
async fn changing_a_prompt_that_is_not_there_answers_not_found() {
    let fixture = Fixture::new("presets-prompt-gone");

    let (status, body) = put(
        fixture.app(),
        "/api/presets/chat-completion/Default/prompts/nothing",
        json!({"name": "Nothing", "content": ""}),
    )
    .await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(
        body["error"]["message"]
            .as_str()
            .expect("a message")
            .contains("nothing")
    );
}

#[tokio::test]
async fn writes_the_order_for_the_character_id_sillytavern_reads() {
    let fixture = Fixture::new("presets-order");

    let (status, _) = put(
        fixture.app(),
        "/api/presets/chat-completion/Default/order",
        json!({"order": [
            {"identifier": "chatHistory", "enabled": true},
            {"identifier": "main", "enabled": false},
        ]}),
    )
    .await;

    assert_eq!(status, StatusCode::NO_CONTENT);
    let preset = read_preset(&fixture, "Default");
    let order: Vec<(&str, bool)> = preset
        .order()
        .iter()
        .map(|entry| (entry.identifier.as_str(), entry.enabled))
        .collect();
    assert_eq!(order, [("chatHistory", true), ("main", false)]);
    assert!(!preset.is_enabled("main"));
    assert_eq!(
        preset.enabled_prompts().len(),
        1,
        "the order decides which prompts go in"
    );
    let kept = preset
        .prompt_order
        .iter()
        .find(|list| list.character_id != ORDER_CHARACTER)
        .expect("the order the file already had");
    assert_eq!(kept.order.len(), 11, "another character's order changed");
}

/// A preset the API changed is one SillyTavern's own format reads back, with
/// every key taverne does not know still in its place.
#[tokio::test]
async fn a_preset_the_api_changed_still_reads_as_the_shipped_one_did() {
    let fixture = Fixture::new("presets-format");
    let before = read_preset(&fixture, "Default");

    put(
        fixture.app(),
        "/api/presets/chat-completion/Default/prompts/main",
        json!({"name": "Main Prompt", "role": "system", "content": "Short."}),
    )
    .await;

    let after = read_preset(&fixture, "Default");
    assert_eq!(after.temperature, before.temperature);
    assert_eq!(after.openai_max_context, before.openai_max_context);
    assert_eq!(after.unknown, before.unknown);
    assert_eq!(after.keys, before.keys);
}

#[tokio::test]
async fn creates_and_deletes_a_custom_prompt_and_protects_markers() {
    let fixture = Fixture::new("presets-create-delete");

    let (status, created) = ask(
        fixture.app(),
        "POST",
        "/api/presets/chat-completion/Default/prompts",
        json!({
            "name": "Style guide",
            "role": "system",
            "content": "Keep prose vivid.",
            "forbid_overrides": true,
        })
        .into(),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let identifier = created["identifier"]
        .as_str()
        .expect("a generated identifier")
        .to_owned();
    let preset = read_preset(&fixture, "Default");
    let added = preset.prompt(&identifier).expect("the created prompt");
    assert_eq!(added.name, "Style guide");
    assert!(added.forbid_overrides);
    assert!(preset.is_enabled(&identifier));

    let (status, _) = delete(
        fixture.app(),
        "/api/presets/chat-completion/Default/prompts/chatHistory",
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _) = delete(
        fixture.app(),
        "/api/presets/chat-completion/Default/prompts/main",
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _) = delete(
        fixture.app(),
        &format!("/api/presets/chat-completion/Default/prompts/{identifier}"),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let after = read_preset(&fixture, "Default");
    assert!(after.prompt(&identifier).is_none());
    assert!(!after.is_enabled(&identifier));
}
