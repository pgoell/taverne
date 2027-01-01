mod lore;
mod matrix;
mod stabilize;

use axum::http::StatusCode;
use serde_json::{Value, json};
use taverne::store::data_dir::Kind;

use super::super::fake::Answer;
use super::super::{Scene, done, quick};
use crate::ask;

pub(super) const CLAUDE: &str = "anthropic/claude-sonnet-4.5";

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

/// Writes `extension_settings.taverne.caching`, the keys of the `claude`
/// block of SillyTavern's `config.yaml`.
pub(super) fn cache_settings(scene: &Scene, block: Value) {
    let data = scene.fixture.data();
    let mut settings = taverne::store::settings::file::Settings::read(&data).unwrap();
    settings.set(&["extension_settings", "taverne", "caching"], block);
    settings.save(&data).unwrap();
}

/// The indices of the messages a request marks for the provider's cache.
pub(super) fn marked(body: &Value) -> Vec<usize> {
    body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .filter(|(_, message)| message["content"][0]["cache_control"].is_object())
        .map(|(index, _)| index)
        .collect()
}

/// What OpenRouter is sent, without the marks, to hold one turn's prefix
/// against the next.
pub(super) fn plain(body: &Value) -> Vec<Value> {
    body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|message| {
            let content = message["content"]
                .as_str()
                .map_or_else(|| message["content"][0]["text"].clone(), Value::from);
            json!({"role": message["role"], "content": content})
        })
        .collect()
}

/// Three turns with an `anthropic/` model, each answered on the revision the
/// one before left. Answers each request body and each `done.cache_break`.
pub(super) async fn three_turns(scene: &Scene, revision: String) -> (Vec<Value>, Vec<Value>) {
    let mut revision = Value::from(revision);
    let mut cache_breaks = Vec::new();
    for text in ["First.", "Second.", "Third."] {
        let events = scene
            .reply(json!({"revision": revision, "text": text, "model": CLAUDE}))
            .await;
        revision = done(&events)["revision"].clone();
        cache_breaks.push(done(&events)["cache_break"].clone());
    }
    (scene.fake.bodies(), cache_breaks)
}

pub(super) fn three_answers() -> Vec<Answer> {
    vec![
        quick(&["One."], 0),
        quick(&["Two."], 80),
        quick(&["Three."], 90),
    ]
}

/// Locks the in-prompt persona so tests isolate non-persona behaviour.
pub(super) async fn lock_in_prompt_persona(scene: &Scene, fallback: String) -> String {
    let (status, locked) = ask(
        scene.app.clone(),
        "PUT",
        &scene.path("/persona"),
        Some(json!({"avatar": "user-default.png"})),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{locked}");
    let (_, page) = ask(scene.app.clone(), "GET", &scene.path(""), None).await;
    page["revision"].as_str().unwrap_or(&fallback).to_owned()
}

/// An edit inside Turn 3's cached prefix of a merged prompt is a cache break,
/// while an edit after Turn 3's deepest mark leaves the cached prefix intact.
#[tokio::test]
async fn an_edit_inside_the_cached_prefix_of_a_merged_prompt_is_a_cache_break() {
    let mut answers = three_answers();
    answers.push(quick(&["Four."], 0));
    let (scene, revision) = Scene::new("reply-merge-cache", answers).await;
    post_process(&scene, "merge");
    let revision = lock_in_prompt_persona(&scene, revision).await;
    let (_, cache_breaks) = three_turns(&scene, revision).await;
    assert_eq!(cache_breaks, [Value::Null, Value::Null, Value::Null]);
    let (_, page) = ask(scene.app.clone(), "GET", &scene.path(""), None).await;
    let (status, edited) = ask(
        scene.app.clone(),
        "PUT",
        &scene.path("/messages/3"),
        Some(json!({"revision": page["revision"], "text": "Second, edited."})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{edited}");

    let events = scene
        .reply(json!({"revision": edited["revision"], "text": "Fourth.", "model": CLAUDE}))
        .await;

    let found = &done(&events)["cache_break"];
    assert_eq!(
        found["was"],
        json!({"kind": "chat_message", "index": 3}),
        "{found}"
    );
}

#[tokio::test]
async fn a_post_history_prompt_does_not_cause_a_false_cache_break() {
    let (scene, revision) = Scene::new("reply-jailbreak-cache", three_answers()).await;
    let path = scene
        .fixture
        .data()
        .file(Kind::OpenAiSettings, &["Default.json"])
        .unwrap();
    let mut preset: Value = serde_json::from_str(&scene.fixture.text(&path)).unwrap();
    for prompt in preset["prompts"].as_array_mut().unwrap() {
        if prompt["identifier"] == "jailbreak" {
            prompt["content"] = json!("Stay in character.");
        }
    }
    std::fs::write(&path, preset.to_string()).unwrap();
    let revision = lock_in_prompt_persona(&scene, revision).await;

    let (bodies, cache_breaks) = three_turns(&scene, revision).await;

    for pair in bodies.windows(2) {
        let (before, now) = (&pair[0], &pair[1]);
        let deepest = *marked(before).last().expect("a mark");
        assert_eq!(plain(now)[..=deepest], plain(before)[..=deepest]);
        assert!(marked(now).contains(&deepest), "{:?}", marked(now));
    }
    assert_eq!(cache_breaks, [Value::Null, Value::Null, Value::Null]);
}

#[tokio::test]
async fn switching_models_does_not_report_a_cache_break_against_the_earlier_model() {
    let (scene, revision) = Scene::new(
        "reply-model-switch-cache",
        vec![quick(&["One."], 0), quick(&["Two."], 0)],
    )
    .await;
    let first = scene
        .reply(json!({"revision": revision, "text": "First.", "model": CLAUDE}))
        .await;
    let rev = done(&first)["revision"].as_str().unwrap().to_owned();
    let (status, edited) = ask(
        scene.app.clone(),
        "PUT",
        &scene.path("/messages/0"),
        Some(json!({"revision": rev, "text": "Edited greeting."})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{edited}");
    let second = scene
        .reply(json!({
            "revision": edited["revision"],
            "text": "Second.",
            "model": "anthropic/claude-haiku-4.5"
        }))
        .await;

    assert_eq!(done(&second)["cache_break"], Value::Null);
}

#[tokio::test]
async fn direct_claude_prompt_preview_matches_claude_wire_breakpoints() {
    let (scene, revision) = Scene::new("reply-direct-claude-preview", vec![]).await;
    let data = scene.fixture.data();
    let mut settings = taverne::store::settings::file::Settings::read(&data).unwrap();
    settings.set(&["oai_settings", "chat_completion_source"], json!("claude"));
    settings.save(&data).unwrap();

    let mut rev = revision;
    for (is_user, name, text) in [
        (true, "User", "u1"),
        (false, "Bea", "a1"),
        (true, "User", "u2"),
        (false, "Bea", "a2"),
        (true, "User", "u3"),
    ] {
        let (status, added) = ask(
            scene.app.clone(),
            "POST",
            &scene.path("/messages"),
            Some(json!({"revision": rev, "is_user": is_user, "name": name, "text": text})),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{added}");
        rev = added["revision"].as_str().unwrap().to_owned();
    }
    let path = data.file(Kind::OpenAiSettings, &["Default.json"]).unwrap();
    let mut preset: Value = serde_json::from_str(&scene.fixture.text(&path)).unwrap();
    for prompt in preset["prompts"].as_array_mut().unwrap() {
        if prompt["identifier"] == "jailbreak" {
            prompt["content"] = json!("Stay in character.");
        }
    }
    std::fs::write(&path, preset.to_string()).unwrap();

    let (status, preview) = ask(
        scene.app.clone(),
        "POST",
        &scene.path("/reply/prompt"),
        Some(json!({"revision": rev, "model": "claude-sonnet-4-5"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    let cached_until = preview["cached_until"].as_u64().expect("cached_until") as usize;
    let messages = preview["messages"].as_array().unwrap();
    assert_eq!(
        messages[cached_until]["content"], "u2",
        "direct Claude merges trailing jailbreak into u3 so depth 2 lands on u2: {messages:?}"
    );
}

#[tokio::test]
async fn the_settings_choose_the_marks_and_their_lifetime() {
    let (scene, revision) = Scene::new("reply-cache-settings", vec![quick(&["One."], 0)]).await;
    cache_settings(
        &scene,
        json!({"cachingAtDepth": -1, "enableSystemPromptCache": true, "extendedTTL": true}),
    );

    scene
        .reply(json!({"revision": revision, "text": "First.", "model": CLAUDE}))
        .await;

    let body = &scene.fake.bodies()[0];
    let system = plain(body)
        .iter()
        .take_while(|message| message["role"] == "system")
        .count();
    assert_eq!(marked(body), [system - 1]);
    assert_eq!(
        body["messages"][system - 1]["content"][0]["cache_control"],
        json!({"type": "ephemeral", "ttl": "1h"})
    );
}

#[tokio::test]
async fn caching_turned_off_in_the_settings_marks_nothing() {
    let (scene, revision) = Scene::new("reply-cache-off", vec![quick(&["One."], 0)]).await;
    cache_settings(
        &scene,
        json!({"cachingAtDepth": -1, "enableSystemPromptCache": false}),
    );

    scene
        .reply(json!({"revision": revision, "text": "First.", "model": CLAUDE}))
        .await;

    assert_eq!(marked(&scene.fake.bodies()[0]), Vec::<usize>::new());
}

/// An `anthropic/` model caches only what a request marks, so each turn marks
/// the system prompts and a place in the history, and the next turn starts
/// with every message up to the deepest of those marks unchanged and marks it
/// again, which is the prefix the provider reads back.
#[tokio::test]
async fn each_turn_marks_the_prefix_the_next_turn_starts_with() {
    let (scene, revision) = Scene::new("reply-cache", three_answers()).await;
    let revision = lock_in_prompt_persona(&scene, revision).await;

    let (bodies, cache_breaks) = three_turns(&scene, revision).await;

    for pair in bodies.windows(2) {
        let (before, now) = (&pair[0], &pair[1]);
        let deepest = *marked(before).last().expect("a mark");
        assert_eq!(plain(now)[..=deepest], plain(before)[..=deepest]);
        assert!(marked(now).contains(&deepest), "{:?}", marked(now));
    }
    let system = plain(&bodies[0])
        .iter()
        .take_while(|message| message["role"] == "system")
        .count();
    assert!(
        marked(&bodies[0]).contains(&(system - 1)),
        "the system prompts the request opens with are marked"
    );
    assert_eq!(cache_breaks, [Value::Null, Value::Null, Value::Null]);
}

/// With `stabilizePrefix` turned off, a persona description injected at a depth
/// moves with the chat, so the prompt stops starting with the one before ahead
/// of the deepest mark, and the reply says where.
#[tokio::test]
async fn a_text_injected_at_a_depth_is_reported_as_a_cache_break() {
    let (scene, revision) = Scene::new("reply-cache-break", three_answers()).await;
    cache_settings(&scene, json!({"stabilizePrefix": false}));

    let (_, cache_breaks) = three_turns(&scene, revision).await;

    assert!(
        cache_breaks[0].is_null(),
        "the first turn has nothing to hold against"
    );
    let reported: Vec<&Value> = cache_breaks
        .iter()
        .filter(|found| !found.is_null())
        .collect();
    assert!(!reported.is_empty(), "{cache_breaks:?}");
    assert!(
        reported
            .iter()
            .any(|found| found["was"]["kind"] == "at_depth" || found["now"]["kind"] == "at_depth"),
        "{reported:?}"
    );
}

#[tokio::test]
async fn an_unmarked_model_has_no_preview_breakpoint_or_cache_break_after_an_edit() {
    let model = super::super::MODEL;
    let (scene, revision) = Scene::new("unmarked", vec![quick(&["OK."], 0); 16]).await;
    let mut revision = Value::from(revision);
    let mut breaks = Vec::new();
    for turn in 0..16 {
        if turn == 8 {
            let (status, edited) = ask(
                scene.app.clone(),
                "PUT",
                &scene.path("/messages/0"),
                Some(json!({"revision": revision, "text": "Edited greeting."})),
            )
            .await;
            assert_eq!(status, StatusCode::OK, "{edited}");
            revision = edited["revision"].clone();
        }
        let events = scene
            .reply(json!({"revision": revision, "text": format!("Turn {turn}"), "model": model}))
            .await;
        revision = done(&events)["revision"].clone();
        breaks.push(done(&events)["cache_break"].clone());
    }
    let (status, preview) = ask(
        scene.app.clone(),
        "POST",
        &scene.path("/reply/prompt"),
        Some(json!({"revision": revision, "text": "Next.", "model": model})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    let bodies = scene.fake.bodies();
    assert_eq!(bodies.len(), 16);
    assert!(bodies.iter().all(|body| marked(body).is_empty()));
    assert_eq!(preview["cached_until"], Value::Null, "{breaks:?}");
    assert!(breaks.iter().all(Value::is_null), "{breaks:?}");
}
