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
