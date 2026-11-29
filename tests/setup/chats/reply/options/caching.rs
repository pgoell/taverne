use axum::http::StatusCode;
use serde_json::{Value, json};
use taverne::store::data_dir::Kind;

use super::super::{CLAUDE, Scene, done, quick, three_answers, three_turns};
use crate::ask;

/// Sets the preset's `custom_prompt_post_processing`, and gives its
/// auxiliary prompt a text, so that three system messages lead the prompt.
pub(in super::super) fn post_process(scene: &Scene, mode: &str) {
    let path = scene
        .fixture
        .data()
        .file(Kind::OpenAiSettings, &["Default.json"])
        .unwrap();
    let mut preset: Value = serde_json::from_str(&scene.fixture.text(&path)).unwrap();
    preset["custom_prompt_post_processing"] = json!(mode);
    for prompt in preset["prompts"].as_array_mut().unwrap() {
        if prompt["identifier"] == "nsfw" {
            prompt["content"] = json!("Stay in the scene.");
        }
    }
    std::fs::write(&path, preset.to_string()).unwrap();
}

/// Merging joins the system prompts into one message, so the request holds
/// fewer messages than the built prompt. An edit to the reply just before the
/// deepest mark is still inside the prefix the provider cached, and the reply
/// says so.
#[tokio::test]
async fn an_edit_inside_the_cached_prefix_of_a_merged_prompt_is_a_cache_break() {
    let mut answers = three_answers();
    answers.push(quick(&["Four."], 0));
    let (scene, revision) = Scene::new("reply-merge-cache", answers).await;
    post_process(&scene, "merge");
    let (status, locked) = ask(
        scene.app.clone(),
        "PUT",
        &scene.path("/persona"),
        Some(json!({"avatar": "user-default.png"})),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{locked}");
    let (_, page) = ask(scene.app.clone(), "GET", &scene.path(""), None).await;
    let revision = page["revision"].as_str().unwrap_or(&revision).to_owned();
    let (_, cache_breaks) = three_turns(&scene, revision).await;
    assert_eq!(cache_breaks, [Value::Null, Value::Null, Value::Null]);
    let (_, page) = ask(scene.app.clone(), "GET", &scene.path(""), None).await;
    let (status, edited) = ask(
        scene.app.clone(),
        "PUT",
        &scene.path("/messages/4"),
        Some(json!({"revision": page["revision"], "text": "Two, edited."})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{edited}");

    let events = scene
        .reply(json!({"revision": edited["revision"], "text": "Fourth.", "model": CLAUDE}))
        .await;

    let found = &done(&events)["cache_break"];
    assert_eq!(
        found["was"],
        json!({"kind": "chat_message", "index": 4}),
        "{found}"
    );
}
