use axum::http::StatusCode;
use serde_json::{Value, json};
use taverne::store::data_dir::Kind;

use super::{Scene, asking, calling, named};
use crate::chats::reply::quick;
use crate::named as file_named;

fn read(scene: &Scene, kind: Kind, name: &str) -> Value {
    let path = file_named(&scene.fixture.data(), kind, name);
    serde_json::from_str(&scene.fixture.text(&path)).unwrap()
}

#[tokio::test]
async fn a_lorebook_entry_is_proposed_from_what_the_book_holds() {
    let scene = Scene::new(
        "assistant-lorebook",
        vec![
            calling(&[("c1", "read_lorebook", json!({"lorebook": "Lorebook"}))]),
            calling(&[(
                "c2",
                "propose_lorebook_entry",
                json!({"lorebook": "Lorebook", "uid": 0, "summary": "More keys.",
                    "fields": {"key": ["engine", "machine"]}}),
            )]),
            quick(&["I proposed more keys."], 0),
        ],
    )
    .await;

    let events = scene.ask(asking("Give the engine entry more keys.")).await;

    let proposals = named(&events, "proposal");
    assert_eq!(
        proposals[0]["target"],
        json!({"area": "lorebook_entry", "lorebook": "Lorebook", "uid": 0})
    );
    assert_eq!(proposals[0]["title"], "Lorebook: The engine");
    assert_eq!(
        proposals[0]["fields"],
        json!([{"key": "key", "before": ["engine"], "after": ["engine", "machine"]}])
    );

    let (status, applied) = scene
        .apply(json!({"target": proposals[0]["target"], "fields": proposals[0]["fields"]}))
        .await;

    assert_eq!(status, StatusCode::OK, "{applied}");
    let book = read(&scene, Kind::Worlds, "Lorebook.json");
    assert_eq!(book["entries"]["0"]["key"], json!(["engine", "machine"]));
    assert_eq!(book["entries"]["0"]["content"], "The engine fills a hall.");
}

#[tokio::test]
async fn a_new_entry_in_a_new_lorebook_makes_both() {
    let scene = Scene::new("assistant-lorebook-new", vec![]).await;

    let (status, applied) = scene
        .apply(json!({
            "target": {"area": "lorebook_entry", "lorebook": "Harbour"},
            "fields": [
                {"key": "comment", "before": "", "after": "The docks"},
                {"key": "key", "before": [], "after": ["docks"]},
                {"key": "content", "before": "", "after": "Fog over the docks."},
            ],
        }))
        .await;

    assert_eq!(status, StatusCode::OK, "{applied}");
    let book = read(&scene, Kind::Worlds, "Harbour.json");
    let entry = &book["entries"]["0"];
    assert_eq!(entry["content"], "Fog over the docks.");
    assert_eq!(entry["key"], json!(["docks"]));
    assert_eq!(
        entry["probability"], 100,
        "the rest comes from the template"
    );
}

#[tokio::test]
async fn a_new_prompt_goes_last_and_on() {
    let scene = Scene::new(
        "assistant-prompt",
        vec![
            calling(&[(
                "c1",
                "propose_prompt",
                json!({"summary": "A style prompt.",
                    "fields": {"name": "Style", "content": "Write short lines."}}),
            )]),
            quick(&["I proposed a style prompt."], 0),
        ],
    )
    .await;

    let events = scene.ask(asking("Add a style prompt.")).await;
    let proposal = named(&events, "proposal")[0];
    assert_eq!(
        proposal["target"],
        json!({"area": "prompt", "preset": "Default"})
    );

    let (status, applied) = scene
        .apply(json!({"target": proposal["target"], "fields": proposal["fields"]}))
        .await;

    assert_eq!(status, StatusCode::OK, "{applied}");
    let preset = read(&scene, Kind::OpenAiSettings, "Default.json");
    let prompt = preset["prompts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|prompt| prompt["name"] == "Style")
        .unwrap();
    assert_eq!(prompt["content"], "Write short lines.");
    let order = preset["prompt_order"]
        .as_array()
        .unwrap()
        .iter()
        .find(|order| order["character_id"] == 100_001)
        .unwrap();
    let last = order["order"].as_array().unwrap().last().unwrap();
    assert_eq!(last["identifier"], prompt["identifier"]);
    assert_eq!(last["enabled"], true);
}

#[tokio::test]
async fn a_marker_only_turns_on_or_off() {
    let scene = Scene::new(
        "assistant-marker",
        vec![
            calling(&[(
                "c1",
                "propose_prompt",
                json!({"identifier": "chatHistory", "summary": "x",
                    "fields": {"content": "nope"}}),
            )]),
            quick(&["Sorry."], 0),
        ],
    )
    .await;

    let events = scene.ask(asking("Rewrite the chat history.")).await;

    let tools = named(&events, "tool");
    assert_eq!(
        tools[0]["error"],
        "chatHistory is a marker: only `enabled` can change"
    );
}

#[tokio::test]
async fn samplers_are_written_to_the_preset() {
    let scene = Scene::new("assistant-samplers", vec![]).await;
    let before = read(&scene, Kind::OpenAiSettings, "Default.json")["temperature"].clone();

    let (status, applied) = scene
        .apply(json!({
            "target": {"area": "preset", "preset": "Default"},
            "fields": [{"key": "temperature", "before": before, "after": 0.7}],
        }))
        .await;

    assert_eq!(status, StatusCode::OK, "{applied}");
    let preset = read(&scene, Kind::OpenAiSettings, "Default.json");
    assert_eq!(preset["temperature"], 0.7);
}

#[tokio::test]
async fn a_regex_script_is_made_then_changed() {
    let scene = Scene::new("assistant-regex", vec![]).await;

    let (status, made) = scene
        .apply(json!({
            "target": {"area": "regex"},
            "fields": [
                {"key": "scriptName", "before": "", "after": "No asterisks"},
                {"key": "findRegex", "before": "", "after": "/\\*/g"},
            ],
        }))
        .await;

    assert_eq!(status, StatusCode::OK, "{made}");
    let id = made["target"].as_str().unwrap();
    let (status, changed) = scene
        .apply(json!({
            "target": {"area": "regex", "id": id},
            "fields": [{"key": "disabled", "before": false, "after": true}],
        }))
        .await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    let scripts = scene.fixture.settings()["extension_settings"]["regex"].clone();
    assert_eq!(scripts.as_array().unwrap().len(), 1);
    assert_eq!(scripts[0]["scriptName"], "No asterisks");
    assert_eq!(scripts[0]["disabled"], true);
    assert_eq!(scripts[0]["placement"], json!([2]));
}

#[tokio::test]
async fn a_quick_reply_in_a_new_set_makes_the_set() {
    let scene = Scene::new("assistant-quick-reply", vec![]).await;

    let (status, applied) = scene
        .apply(json!({
            "target": {"area": "quick_reply", "set": "Moves"},
            "fields": [
                {"key": "label", "before": "", "after": "Look"},
                {"key": "message", "before": "", "after": "/send I look around."},
            ],
        }))
        .await;

    assert_eq!(status, StatusCode::OK, "{applied}");
    let set = read(&scene, Kind::QuickReplies, "Moves.json");
    assert_eq!(set["qrList"][0]["label"], "Look");
    assert_eq!(set["qrList"][0]["message"], "/send I look around.");
    assert_eq!(set["idIndex"], set["qrList"][0]["id"].as_i64().unwrap() + 1);
}

#[tokio::test]
async fn a_persona_is_proposed_and_written() {
    let scene = Scene::new(
        "assistant-persona",
        vec![
            calling(&[(
                "c1",
                "propose_persona",
                json!({"avatar": "ada.png", "summary": "A new title.",
                    "fields": {"title": "Countess"}}),
            )]),
            quick(&["I proposed a title."], 0),
        ],
    )
    .await;

    let events = scene.ask(asking("Make Ada a countess.")).await;
    let proposal = named(&events, "proposal")[0];
    assert_eq!(proposal["title"], "Ada Lovelace");
    assert_eq!(
        proposal["fields"],
        json!([{"key": "title", "before": "Engineer", "after": "Countess"}])
    );

    let (status, applied) = scene
        .apply(json!({"target": proposal["target"], "fields": proposal["fields"]}))
        .await;

    assert_eq!(status, StatusCode::OK, "{applied}");
    let described = &scene.fixture.settings()["power_user"]["persona_descriptions"]["ada.png"];
    assert_eq!(described["title"], "Countess");
    assert_eq!(described["depth"], 5, "the other fields stay");
}

#[tokio::test]
async fn a_number_written_another_way_changes_nothing() {
    let scene = Scene::new(
        "assistant-same-number",
        vec![
            calling(&[(
                "c1",
                "propose_preset_settings",
                json!({"summary": "x", "fields": {"temperature": 1.0}}),
            )]),
            quick(&["It is 1 already."], 0),
        ],
    )
    .await;

    let events = scene.ask(asking("Set the temperature to 1.")).await;

    assert!(named(&events, "proposal").is_empty());
    let tools = named(&events, "tool");
    assert!(
        tools[0]["error"]
            .as_str()
            .unwrap()
            .starts_with("the proposal changes nothing"),
        "{}",
        tools[0]
    );
}

#[tokio::test]
async fn a_new_lorebook_entry_keeps_zero_and_false_fields_that_differ_from_template() {
    let scene = Scene::new(
        "assistant-lorebook-zeroes",
        vec![
            calling(&[(
                "c1",
                "propose_lorebook_entry",
                json!({
                    "lorebook": "Harbour",
                    "summary": "Depth zero entry.",
                    "fields": {
                        "comment": "Harbour note",
                        "key": ["harbour"],
                        "content": "Fog at the pier.",
                        "position": 4,
                        "depth": 0,
                        "order": 0,
                        "selective": false,
                    }
                }),
            )]),
            quick(&["Proposed."], 0),
        ],
    )
    .await;

    let events = scene.ask(asking("Add a depth 0 harbour entry.")).await;
    let proposal = named(&events, "proposal")[0];

    let (status, applied) = scene
        .apply(json!({"target": proposal["target"], "fields": proposal["fields"]}))
        .await;

    assert_eq!(status, StatusCode::OK, "{applied}");
    let book = read(&scene, Kind::Worlds, "Harbour.json");
    let entry = &book["entries"]["0"];
    assert_eq!(entry["depth"], 0);
    assert_eq!(entry["order"], 0);
    assert_eq!(entry["selective"], false);
}

#[tokio::test]
async fn updating_a_lorebook_entry_keeps_its_existing_map_key() {
    let scene = Scene::new("assistant-lorebook-mapkey", vec![]).await;
    taverne::store::worlds::Worlds::new(&scene.fixture.data())
        .save(
            "OddKeys",
            &json!({"entries": {"entry_zero": {"uid": 0, "comment": "Old", "content": "Before"}}}),
        )
        .unwrap();

    let (status, applied) = scene
        .apply(json!({
            "target": {"area": "lorebook_entry", "lorebook": "OddKeys", "uid": 0},
            "fields": [{"key": "content", "before": "Before", "after": "After"}],
        }))
        .await;

    assert_eq!(status, StatusCode::OK, "{applied}");
    let book = read(&scene, Kind::Worlds, "OddKeys.json");
    let entries = book["entries"].as_object().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries["entry_zero"]["content"], "After");
}

#[tokio::test]
async fn new_entity_preserves_explicit_overrides_of_non_zero_defaults() {
    let scene = Scene::new(
        "assistant-defaults-preserved",
        vec![
            calling(&[
                (
                    "c1",
                    "propose_lorebook_entry",
                    json!({
                        "lorebook": "DefaultsBook",
                        "summary": "Entry overriding defaults.",
                        "fields": {
                            "comment": "Dock",
                            "key": ["dock"],
                            "content": "Quiet dock.",
                            "selective": false,
                            "useProbability": false,
                            "order": 0,
                            "depth": 0,
                        },
                    }),
                ),
                (
                    "c2",
                    "propose_prompt",
                    json!({
                        "summary": "Disabled draft prompt.",
                        "fields": {
                            "name": "Draft",
                            "content": "Keep brief.",
                            "enabled": false,
                        },
                    }),
                ),
                (
                    "c3",
                    "propose_regex_script",
                    json!({
                        "summary": "Script with runOnEdit off.",
                        "fields": {
                            "scriptName": "Strip",
                            "findRegex": "/foo/g",
                            "runOnEdit": false,
                        },
                    }),
                ),
            ]),
            quick(&["Proposed all three."], 0),
        ],
    )
    .await;

    let events = scene.ask(asking("Create all three with overrides.")).await;
    let proposals = named(&events, "proposal");
    assert_eq!(proposals.len(), 3);

    for proposal in &proposals {
        let (status, applied) = scene
            .apply(json!({"target": proposal["target"], "fields": proposal["fields"]}))
            .await;
        assert_eq!(status, StatusCode::OK, "{applied}");
    }

    let book = read(&scene, Kind::Worlds, "DefaultsBook.json");
    let entry = &book["entries"]["0"];
    assert_eq!(entry["selective"], false);
    assert_eq!(entry["useProbability"], false);
    assert_eq!(entry["order"], 0);
    assert_eq!(entry["depth"], 0);

    let preset = read(&scene, Kind::OpenAiSettings, "Default.json");
    let draft = preset["prompts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "Draft")
        .unwrap();
    let order = preset["prompt_order"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["character_id"] == 100_001)
        .unwrap()["order"]
        .as_array()
        .unwrap();
    let entry_order = order
        .iter()
        .find(|item| item["identifier"] == draft["identifier"])
        .unwrap();
    assert_eq!(entry_order["enabled"], false);

    let scripts = scene.fixture.settings()["extension_settings"]["regex"].clone();
    assert_eq!(scripts[0]["runOnEdit"], false);
}

#[tokio::test]
async fn parallel_lorebook_applies_never_drop_entries() {
    let scene = Scene::new("assistant-parallel-worlds", vec![]).await;
    let handles: Vec<_> = (0..5)
        .map(|i| {
            let payload = json!({
                "target": {"area": "lorebook_entry", "lorebook": "Concurrent"},
                "fields": [
                    {"key": "comment", "before": "", "after": format!("Entry {i}")},
                    {"key": "key", "before": [], "after": [format!("k{i}")]},
                    {"key": "content", "before": "", "after": format!("Fact {i}")},
                ],
            });
            scene.apply(payload)
        })
        .collect();
    let results = futures_util::future::join_all(handles).await;
    for (status, body) in results {
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    let book = read(&scene, Kind::Worlds, "Concurrent.json");
    assert_eq!(book["entries"].as_object().unwrap().len(), 5);
}

#[tokio::test]
async fn validates_regex_syntax_test_tool_and_apply_guards() {
    let scene = Scene::new(
        "assistant-regex-and-guards",
        vec![
            calling(&[
                (
                    "c1",
                    "test_regex",
                    json!({
                        "findRegex": "/\\*([^*]+)\\*/g",
                        "replaceString": "$1",
                        "samples": ["*waves* hello", "plain text"],
                    }),
                ),
                (
                    "c2",
                    "propose_regex_script",
                    json!({
                        "summary": "Broken regex.",
                        "fields": {"scriptName": "Bad", "findRegex": "/[unclosed/g"},
                    }),
                ),
                (
                    "c3",
                    "propose_prompt",
                    json!({
                        "summary": "Bad role.",
                        "fields": {"name": "Bad", "role": "developer", "content": "hi"},
                    }),
                ),
            ]),
            quick(&["Checked."], 0),
        ],
    )
    .await;

    let events = scene
        .ask(asking("Test regex and try invalid fields."))
        .await;
    let tools = named(&events, "tool");
    assert_eq!(tools[0]["error"], Value::Null);
    assert!(
        tools[1]["error"]
            .as_str()
            .unwrap()
            .contains("not a valid regex")
    );
    assert!(
        tools[2]["error"]
            .as_str()
            .unwrap()
            .contains("must be one of")
    );

    let (status, _) = scene
        .apply(json!({
            "target": {"area": "prompt", "preset": "Default", "identifier": "chatHistory"},
            "fields": [{"key": "content", "before": "", "after": "hijack"}],
        }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _) = scene
        .apply(json!({
            "target": {"area": "lorebook_entry", "lorebook": "Harbour"},
            "fields": [{"key": "content", "before": "", "after": "No title"}],
        }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _) = scene
        .apply(json!({
            "target": {"area": "character", "card": "Bea"},
            "fields": [{"key": "world", "before": "", "after": "Harbour"}],
        }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let bea = taverne::store::characters::Characters::new(scene.fixture.data())
        .read("Bea")
        .unwrap();
    assert_eq!(bea.card.extensions.world, "Harbour");
}

#[tokio::test]
async fn corrupted_lorebook_is_not_wiped_and_custom_map_keys_update_in_place() {
    let scene = Scene::new("assistant-worlds-safety", vec![]).await;
    let bad_path = file_named(&scene.fixture.data(), Kind::Worlds, "Broken.json");
    std::fs::write(&bad_path, "{not valid json").unwrap();

    let (status, _) = scene
        .apply(json!({
            "target": {"area": "lorebook_entry", "lorebook": "Broken"},
            "fields": [{"key": "comment", "before": "", "after": "Fresh"}],
        }))
        .await;
    assert_ne!(status, StatusCode::OK);
    assert_eq!(scene.fixture.text(&bad_path), "{not valid json");

    let custom_path = file_named(&scene.fixture.data(), Kind::Worlds, "CustomKeys.json");
    std::fs::write(
        &custom_path,
        r#"{"entries":{"entry_alpha":{"uid":7,"comment":"Old","key":["a"],"content":"Body"}}}"#,
    )
    .unwrap();
    let (status, applied) = scene
        .apply(json!({
            "target": {"area": "lorebook_entry", "lorebook": "CustomKeys", "uid": 7},
            "fields": [{"key": "comment", "before": "Old", "after": "New"}],
        }))
        .await;
    assert_eq!(status, StatusCode::OK, "{applied}");
    let book = read(&scene, Kind::Worlds, "CustomKeys.json");
    assert_eq!(book["entries"].as_object().unwrap().len(), 1);
    assert_eq!(book["entries"]["entry_alpha"]["comment"], "New");
}
