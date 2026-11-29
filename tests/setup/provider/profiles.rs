use axum::http::StatusCode;
use serde_json::{Value, json};
use taverne::store::data_dir::Kind;

use crate::chats::{BEA, bea, route, start};
use crate::{Fixture, ask, delete, get, named, put};

fn write(fixture: &Fixture, kind: Kind, name: &str, body: &Value) {
    let path = named(&fixture.data(), kind, &format!("{name}.json"));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body.to_string()).unwrap();
}

async fn post(fixture: &Fixture, path: &str, sent: Value) -> (StatusCode, Value) {
    ask(fixture.app(), "POST", path, Some(sent)).await
}

/// A data folder with a second chat completion preset, a second text
/// completion preset, and an instruct and a context template to switch to.
fn stocked(label: &str) -> Fixture {
    let fixture = Fixture::new(label);
    write(
        &fixture,
        Kind::OpenAiSettings,
        "Terse",
        &json!({"temperature": 0.2}),
    );
    write(
        &fixture,
        Kind::TextGenSettings,
        "Mirostat",
        &json!({"mirostat_mode": 2}),
    );
    write(
        &fixture,
        Kind::Instruct,
        "ChatML",
        &json!({"input_sequence": "<|im_start|>user", "output_sequence": "<|im_start|>assistant"}),
    );
    write(
        &fixture,
        Kind::Context,
        "ChatML",
        &json!({"story_string": "{{system}}"}),
    );
    fixture
}

#[tokio::test]
async fn a_profile_is_kept_in_the_connection_managers_settings() {
    let fixture = stocked("profiles-kept");

    let (status, made) = post(
        &fixture,
        "/api/profiles",
        json!({"name": " Claude ", "mode": "cc", "api": "claude", "model": "claude-sonnet-4", "preset": "Terse"}),
    )
    .await;

    assert_eq!(status, StatusCode::OK, "{made}");
    assert_eq!(made["name"], "Claude");
    let id = made["id"].as_str().unwrap().to_owned();
    assert!(!id.is_empty());
    let stored = &fixture.settings()["extension_settings"]["connectionManager"]["profiles"];
    assert_eq!(stored[0], made);
    let (_, listed) = get(fixture.app(), "/api/profiles").await;
    assert_eq!(listed, json!({"selected": null, "profiles": [made]}));
}

#[tokio::test]
async fn a_profile_sillytavern_wrote_keeps_its_keys() {
    let fixture = stocked("profiles-sillytavern");
    let written = json!({
        "id": "f00",
        "mode": "tc",
        "name": "Local",
        "exclude": ["tokenizer"],
        "api": "koboldcpp",
        "api-url": "http://127.0.0.1:5001",
        "instruct-state": "true",
        "some-future-key": "kept"
    });
    let (status, _) = put(fixture.app(), "/api/profiles/f00", written.clone()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    put_settings(&fixture, json!([written.clone()]));

    let (_, listed) = get(fixture.app(), "/api/profiles").await;
    assert_eq!(listed["profiles"][0], written);

    let renamed =
        json!({"name": "Kobold", "mode": "tc", "api": "koboldcpp", "some-future-key": "kept"});
    let (status, replaced) = put(fixture.app(), "/api/profiles/f00", renamed).await;
    assert_eq!(status, StatusCode::OK, "{replaced}");
    assert_eq!(replaced["id"], "f00");
    assert_eq!(
        fixture.settings()["extension_settings"]["connectionManager"]["profiles"][0],
        json!({"id": "f00", "name": "Kobold", "mode": "tc", "api": "koboldcpp", "some-future-key": "kept"})
    );
}

fn put_settings(fixture: &Fixture, profiles: Value) {
    let mut settings = fixture.settings();
    settings["extension_settings"]["connectionManager"] =
        json!({"selectedProfile": null, "profiles": profiles});
    std::fs::write(fixture.data().settings(), settings.to_string()).unwrap();
}

#[tokio::test]
async fn switching_a_profile_changes_provider_model_preset_templates_and_key() {
    let fixture = stocked("profiles-switch");
    let (_, keys) = put(
        fixture.app(),
        "/api/keys/claude",
        json!({"key": "sk-ant-made-up-first-111", "label": "work"}),
    )
    .await;
    let first = keys["keys"][0]["id"].as_str().unwrap().to_owned();
    put(
        fixture.app(),
        "/api/keys/claude",
        json!({"key": "sk-ant-made-up-second-222"}),
    )
    .await;
    let (_, claude) = post(
        &fixture,
        "/api/profiles",
        json!({"name": "Claude", "mode": "cc", "api": "claude", "model": "claude-sonnet-4", "preset": "Terse", "secret-id": first}),
    )
    .await;
    let (_, local) = post(
        &fixture,
        "/api/profiles",
        json!({
            "name": "Local", "mode": "tc", "api": "vllm", "model": "qwen3",
            "api-url": "http://127.0.0.1:8001", "preset": "Mirostat",
            "instruct": "ChatML", "instruct-state": "true", "context": "ChatML"
        }),
    )
    .await;

    let apply =
        |profile: &Value| format!("/api/profiles/{}/apply", profile["id"].as_str().unwrap());
    let (status, applied) = post(&fixture, &apply(&claude), json!({})).await;
    assert_eq!(status, StatusCode::OK, "{applied}");
    assert_eq!(applied["skipped"], json!([]));
    let settings = fixture.settings();
    assert_eq!(settings["main_api"], "openai");
    assert_eq!(settings["oai_settings"]["chat_completion_source"], "claude");
    assert_eq!(settings["oai_settings"]["claude_model"], "claude-sonnet-4");
    assert_eq!(settings["oai_settings"]["preset_settings_openai"], "Terse");
    let (_, keys) = get(fixture.app(), "/api/keys/claude").await;
    assert_eq!(
        keys["hint"], "*******111",
        "the profile's key is the one in use"
    );

    let (status, applied) = post(&fixture, &apply(&local), json!({})).await;
    assert_eq!(status, StatusCode::OK, "{applied}");
    let settings = fixture.settings();
    assert_eq!(settings["main_api"], "textgenerationwebui");
    let textgen = &settings["textgenerationwebui_settings"];
    assert_eq!(textgen["type"], "vllm");
    assert_eq!(textgen["vllm_model"], "qwen3");
    assert_eq!(textgen["server_urls"]["vllm"], "http://127.0.0.1:8001");
    assert_eq!(textgen["preset"], "Mirostat");
    let instruct = &settings["power_user"]["instruct"];
    assert_eq!(instruct["name"], "ChatML");
    assert_eq!(instruct["enabled"], true);
    assert_eq!(instruct["input_sequence"], "<|im_start|>user");
    assert_eq!(
        settings["power_user"]["context"]["story_string"],
        "{{system}}"
    );
    let (_, listed) = get(fixture.app(), "/api/profiles").await;
    assert_eq!(listed["selected"], local["id"]);
}

#[tokio::test]
async fn what_the_data_folder_lacks_is_skipped_and_said() {
    let fixture = stocked("profiles-skipped");
    let (_, made) = post(
        &fixture,
        "/api/profiles",
        json!({"name": "Gone", "mode": "tc", "api": "vllm", "preset": "Nowhere", "instruct": "Nowhere", "secret-id": "nope"}),
    )
    .await;

    let path = format!("/api/profiles/{}/apply", made["id"].as_str().unwrap());
    let (status, applied) = post(&fixture, &path, json!({})).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(applied["skipped"].as_array().unwrap().len(), 3, "{applied}");
    assert_eq!(
        fixture.settings()["textgenerationwebui_settings"]["type"],
        "vllm"
    );
    assert!(fixture.settings()["power_user"]["instruct"]["name"] != "Nowhere");
}

#[tokio::test]
async fn the_connection_in_use_is_captured_as_a_profile_and_applied_back() {
    let fixture = stocked("profiles-capture");
    let (_, made) = post(
        &fixture,
        "/api/profiles",
        json!({"name": "Router", "api": "openrouter", "model": "openai/gpt-4o-mini", "preset": "Terse"}),
    )
    .await;
    post(
        &fixture,
        &format!("/api/profiles/{}/apply", made["id"].as_str().unwrap()),
        json!({}),
    )
    .await;

    let (status, captured) = post(&fixture, "/api/profiles/capture", json!({"name": "Now"})).await;

    assert_eq!(status, StatusCode::OK, "{captured}");
    assert_eq!(captured["api"], "openrouter");
    assert_eq!(captured["model"], "openai/gpt-4o-mini");
    assert_eq!(captured["preset"], "Terse");
    assert_ne!(captured["id"], made["id"]);
}

#[tokio::test]
async fn a_deleted_profile_is_gone_and_unselected() {
    let fixture = stocked("profiles-delete");
    let (_, made) = post(&fixture, "/api/profiles", json!({"name": "Once"})).await;
    let id = made["id"].as_str().unwrap();
    post(&fixture, &format!("/api/profiles/{id}/apply"), json!({})).await;

    let (status, _) = delete(fixture.app(), &format!("/api/profiles/{id}")).await;
    let (again, _) = delete(fixture.app(), &format!("/api/profiles/{id}")).await;

    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(again, StatusCode::NOT_FOUND);
    let (_, listed) = get(fixture.app(), "/api/profiles").await;
    assert_eq!(listed, json!({"selected": null, "profiles": []}));
}

#[tokio::test]
async fn a_profile_needs_a_name() {
    let fixture = stocked("profiles-unnamed");

    let (status, _) = post(&fixture, "/api/profiles", json!({"name": "  "})).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_reply_asks_the_model_of_the_profile_applied() {
    let fixture = stocked("profiles-reply");
    bea(&fixture);
    let (chat, revision) = start(&fixture, BEA, json!({})).await;
    let (_, made) = post(
        &fixture,
        "/api/profiles",
        json!({"name": "Router", "api": "openrouter", "model": "made/up-model"}),
    )
    .await;
    post(
        &fixture,
        &format!("/api/profiles/{}/apply", made["id"].as_str().unwrap()),
        json!({}),
    )
    .await;

    let (status, prompt) = post(
        &fixture,
        &route(BEA, &chat, "/reply/prompt"),
        json!({"revision": revision}),
    )
    .await;

    assert_eq!(status, StatusCode::OK, "{prompt}");
    assert_eq!(prompt["model"], "made/up-model");
}

#[tokio::test]
async fn an_api_alias_points_where_sillytaverns_api_command_does() {
    let fixture = stocked("profiles-alias");
    let (_, keys) = put(
        fixture.app(),
        "/api/keys/horde",
        json!({"key": "horde-made-up-key-0123"}),
    )
    .await;
    let horde_key = keys["keys"][0]["id"].clone();
    let (_, horde) = post(
        &fixture,
        "/api/profiles",
        json!({"name": "Horde", "mode": "tc", "api": "horde", "secret-id": horde_key}),
    )
    .await;
    let (_, router) = post(
        &fixture,
        "/api/profiles",
        json!({"name": "Router text", "mode": "tc", "api": "openrouter-text", "model": "a/model"}),
    )
    .await;
    let apply =
        |profile: &Value| format!("/api/profiles/{}/apply", profile["id"].as_str().unwrap());

    let (_, applied) = post(&fixture, &apply(&horde), json!({})).await;
    assert_eq!(applied["skipped"], json!([]), "{applied}");
    assert_eq!(fixture.settings()["main_api"], "koboldhorde");
    let (_, captured) = post(
        &fixture,
        "/api/profiles/capture",
        json!({"name": "Now", "mode": "tc"}),
    )
    .await;
    assert_eq!(captured["api"], "horde");
    assert_eq!(captured["secret-id"], horde_key);

    post(&fixture, &apply(&router), json!({})).await;
    let settings = fixture.settings();
    assert_eq!(settings["main_api"], "textgenerationwebui");
    assert_eq!(
        settings["textgenerationwebui_settings"]["type"],
        "openrouter"
    );
    assert_eq!(
        settings["textgenerationwebui_settings"]["openrouter_model"],
        "a/model"
    );
    let (_, captured) = post(
        &fixture,
        "/api/profiles/capture",
        json!({"name": "Then", "mode": "tc"}),
    )
    .await;
    assert_eq!(captured["api"], "openrouter-text");
}

#[tokio::test]
async fn a_setting_the_profile_excludes_is_left_as_it_was() {
    let fixture = stocked("profiles-exclude");
    let (_, made) = post(
        &fixture,
        "/api/profiles",
        json!({"name": "P", "api": "openrouter", "model": "x/excluded", "preset": "Terse", "exclude": ["model"]}),
    )
    .await;

    let path = format!("/api/profiles/{}/apply", made["id"].as_str().unwrap());
    let (status, applied) = post(&fixture, &path, json!({})).await;

    assert_eq!(status, StatusCode::OK, "{applied}");
    let settings = fixture.settings();
    assert!(settings["oai_settings"]["openrouter_model"].is_null());
    assert_eq!(settings["oai_settings"]["preset_settings_openai"], "Terse");
}

#[tokio::test]
async fn a_profile_naming_no_provider_still_applies_its_preset_on_a_fresh_folder() {
    let fixture = stocked("profiles-unplaced");
    std::fs::remove_file(fixture.data().settings()).unwrap();
    let (_, made) = post(
        &fixture,
        "/api/profiles",
        json!({"name": "P", "mode": "cc", "preset": "Terse", "model": "x/nowhere"}),
    )
    .await;

    let path = format!("/api/profiles/{}/apply", made["id"].as_str().unwrap());
    let (status, applied) = post(&fixture, &path, json!({})).await;

    assert_eq!(status, StatusCode::OK, "{applied}");
    let settings = fixture.settings();
    assert_eq!(settings["main_api"], "openai");
    assert_eq!(settings["oai_settings"]["preset_settings_openai"], "Terse");
    assert_eq!(applied["skipped"].as_array().unwrap().len(), 1, "{applied}");
}
