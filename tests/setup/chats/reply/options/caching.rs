use axum::http::StatusCode;
use serde_json::{Value, json};
use taverne::store::data_dir::Kind;

use super::super::fake::Answer;
use super::super::{Scene, done, quick};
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

/// Writes `extension_settings.taverne.caching`, the keys of the `claude`
/// block of SillyTavern's `config.yaml`.
fn cache_settings(scene: &Scene, block: Value) {
    let data = scene.fixture.data();
    let mut settings = taverne::store::settings::file::Settings::read(&data).unwrap();
    settings.set(&["extension_settings", "taverne", "caching"], block);
    settings.save(&data).unwrap();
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

/// The indices of the messages a request marks for the provider's cache.
fn marked(body: &Value) -> Vec<usize> {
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
fn plain(body: &Value) -> Vec<Value> {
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

const CLAUDE: &str = "anthropic/claude-sonnet-4.5";

/// Three turns with an `anthropic/` model, each answered on the revision the
/// one before left. Answers each request body and each `done.cache_break`.
async fn three_turns(scene: &Scene, revision: String) -> (Vec<Value>, Vec<Value>) {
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

fn three_answers() -> Vec<Answer> {
    vec![
        quick(&["One."], 0),
        quick(&["Two."], 80),
        quick(&["Three."], 90),
    ]
}

/// An `anthropic/` model caches only what a request marks, so each turn marks
/// the system prompts and a place in the history, and the next turn starts
/// with every message up to the deepest of those marks unchanged and marks it
/// again, which is the prefix the provider reads back.
#[tokio::test]
async fn each_turn_marks_the_prefix_the_next_turn_starts_with() {
    let (scene, revision) = Scene::new("reply-cache", three_answers()).await;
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

/// A persona description injected at a depth moves with the chat, so the
/// prompt stops starting with the one before ahead of the deepest mark, and
/// the reply says where.
#[tokio::test]
async fn a_text_injected_at_a_depth_is_reported_as_a_cache_break() {
    let (scene, revision) = Scene::new("reply-cache-break", three_answers()).await;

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
