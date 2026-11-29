use axum::http::StatusCode;
use serde_json::{Value, json};
use taverne::store::data_dir::Kind;

use super::{MODEL, Scene, done, quick, streamed};
use crate::ask;

/// The messages the fake model was sent the `nth` time it was asked.
fn sent(scene: &Scene, nth: usize) -> Vec<Value> {
    scene.fake.bodies()[nth]["messages"]
        .as_array()
        .unwrap()
        .clone()
}

/// Sets one field of the preset the chat replies with.
fn preset_field(scene: &Scene, key: &str, value: Value) {
    let path = scene
        .fixture
        .data()
        .file(Kind::OpenAiSettings, &["Default.json"])
        .unwrap();
    let mut preset: Value = serde_json::from_str(&scene.fixture.text(&path)).unwrap();
    preset[key] = value;
    std::fs::write(&path, preset.to_string()).unwrap();
}

#[tokio::test]
async fn an_impersonation_hands_back_the_users_next_message_and_keeps_none_of_it() {
    let (scene, revision) =
        Scene::new("reply-impersonate", vec![quick(&["Hi", ", Bea. "], 0)]).await;

    let events = scene
        .reply(json!({"revision": revision, "kind": "impersonate", "model": MODEL}))
        .await;

    assert_eq!(streamed(&events), "Hi, Bea. ");
    assert!(events.iter().all(|(name, _)| name != "saved"));
    let done = done(&events);
    assert_eq!(done["finish"], "stop");
    assert_eq!(done["text"], "Hi, Bea.");
    assert_eq!(done["index"], Value::Null);
    assert_eq!(done["message"], Value::Null);
    assert_eq!(
        done["revision"],
        json!(revision),
        "the chat file is as it was"
    );
    assert_eq!(scene.texts(), ["Hello, {{user}}."]);
    let asked = sent(&scene, 0);
    let last = asked.last().unwrap();
    assert_eq!(last["role"], "system");
    let prompt = last["content"].as_str().unwrap();
    assert!(
        prompt.starts_with("[Write your next reply from the point of view of Ada Lovelace,"),
        "{prompt}"
    );
}

#[tokio::test]
async fn a_quiet_reply_answers_the_instruction_last_and_keeps_neither() {
    let (scene, revision) =
        Scene::new("reply-quiet", vec![quick(&["Bea greets ", "{{user}}."], 0)]).await;
    let asked = json!({
        "revision": revision,
        "kind": "quiet",
        "text": "Sum up the chat with {{char}} in one line.",
        "model": MODEL,
    });

    let (status, prompt) = ask(
        scene.app.clone(),
        "POST",
        &scene.path("/reply/prompt"),
        Some(asked.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{prompt}");
    let shown = prompt["messages"].as_array().unwrap();
    assert_eq!(
        shown.last().unwrap()["source"],
        json!({"kind": "quiet_prompt"})
    );
    let events = scene.reply(asked).await;

    let done = done(&events);
    assert_eq!(done["text"], "Bea greets {{user}}.");
    assert_eq!(done["index"], Value::Null);
    assert_eq!(done["revision"], json!(revision));
    assert_eq!(scene.texts(), ["Hello, {{user}}."]);
    let asked = sent(&scene, 0);
    assert_eq!(
        asked.last().unwrap(),
        &json!({"role": "system", "content": "Sum up the chat with Bea in one line."})
    );
    assert_eq!(asked[asked.len() - 2]["content"], "Hello, {{user}}.");
}

#[tokio::test]
async fn a_quiet_reply_with_no_instruction_is_refused() {
    let (scene, revision) = Scene::new("reply-quiet-empty", vec![]).await;

    let (status, _) = ask(
        scene.app.clone(),
        "POST",
        &scene.path("/reply"),
        Some(json!({"revision": revision, "kind": "quiet", "text": " ", "model": MODEL})),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(scene.fake.bodies().is_empty());
}

#[tokio::test]
async fn an_impersonation_is_prefilled_as_the_user_and_a_quiet_reply_not_at_all() {
    let answers = vec![quick(&["Me."], 0), quick(&["Summed."], 0)];
    let (scene, revision) = Scene::new("reply-aside-prefill", answers).await;
    preset_field(&scene, "assistant_prefill", json!("Bea:"));
    preset_field(&scene, "assistant_impersonation", json!("User:"));

    let impersonated = scene
        .reply(json!({"revision": revision, "kind": "impersonate", "model": MODEL}))
        .await;
    scene
        .reply(json!({"revision": revision, "kind": "quiet", "text": "Sum up.", "model": MODEL}))
        .await;

    assert_eq!(done(&impersonated)["text"], "Me.");
    let impersonating = sent(&scene, 0);
    assert_eq!(
        impersonating.last().unwrap(),
        &json!({"role": "assistant", "content": "User:"})
    );
    let quiet = sent(&scene, 1);
    assert_eq!(quiet.last().unwrap()["content"], "Sum up.");
    assert_eq!(scene.texts(), ["Hello, {{user}}."]);
}

#[tokio::test]
async fn a_continued_message_takes_the_presets_postfix_before_the_new_text() {
    let answers = vec![quick(&["more."], 0), quick(&["Last."], 0)];
    let (scene, revision) = Scene::new("reply-continue-postfix", answers).await;
    preset_field(&scene, "continue_postfix", json!("\n"));

    let continued = scene
        .reply(json!({"revision": revision, "kind": "continue", "model": MODEL}))
        .await;
    assert_eq!(scene.texts(), ["Hello, {{user}}.\nmore."]);

    preset_field(&scene, "continue_postfix", json!(""));
    let revision = done(&continued)["revision"].clone();
    scene
        .reply(json!({"revision": revision, "kind": "continue", "model": MODEL}))
        .await;
    assert_eq!(scene.texts(), ["Hello, {{user}}.\nmore.Last."]);
}
