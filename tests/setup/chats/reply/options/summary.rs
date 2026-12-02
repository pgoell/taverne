//! The running summary: made by a quiet prompt after the reply that takes a
//! chat past its interval, kept on the message before that reply, and sent
//! with the replies after it.

use std::time::Duration;

use axum::http::StatusCode;
use serde_json::{Value, json};

use super::super::fake::Answer;
use super::super::{MODEL, Scene, done, quick};
use crate::ask;

/// Sets the summary settings `changed` names.
async fn summaries(scene: &Scene, changed: Value) {
    let (status, body) = ask(
        scene.app.clone(),
        "PUT",
        "/api/summary/settings",
        Some(changed),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

/// Sends `text` and reads the reply to its end, answering the chat's revision
/// after it.
async fn send(scene: &Scene, revision: &str, text: &str) -> String {
    let events = scene
        .reply(json!({"revision": revision, "text": text, "model": MODEL}))
        .await;
    done(&events)["revision"].as_str().unwrap().to_owned()
}

/// The summary each message of the chat file holds.
fn memories(scene: &Scene) -> Vec<Option<String>> {
    scene
        .file()
        .messages()
        .map(|message| {
            message
                .extra()
                .and_then(|extra| extra.get("memory"))
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .collect()
}

/// Waits until a message of the chat holds a summary.
async fn summarised(scene: &Scene) -> Vec<Option<String>> {
    for _ in 0..400 {
        let held = memories(scene);
        if held.iter().any(Option::is_some) {
            return held;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("no summary was kept");
}

fn last_message(scene: &Scene, nth: usize) -> Value {
    scene.fake.bodies()[nth]["messages"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone()
}

#[tokio::test]
async fn a_chat_past_the_interval_is_summarised_onto_the_message_before_the_reply() {
    let answers = vec![
        quick(&["One."], 0),
        quick(&["Two."], 0),
        quick(&["Ada met Bea."], 0),
        quick(&["Three."], 0),
    ];
    let (scene, revision) = Scene::new("summary-interval", answers).await;
    summaries(
        &scene,
        json!({"source": "main", "promptInterval": 4, "promptWords": 50, "prompt": "Sum up in {{WORDS}} words.", "template": "[Summary: {{summary}}]", "position": 0}),
    )
    .await;

    let revision = send(&scene, &revision, "Hi.").await;
    assert_eq!(
        scene.fake.bodies().len(),
        1,
        "three messages are short of four"
    );
    send(&scene, &revision, "Again.").await;
    let held = summarised(&scene).await;

    assert_eq!(
        held,
        [None, None, None, Some("Ada met Bea.".to_owned()), None],
        "the summary goes on the message before the reply"
    );
    let asked = last_message(&scene, 2);
    assert_eq!(asked["role"], "system");
    assert_eq!(asked["content"], "Sum up in 50 words.");

    let (_, shown) = ask(scene.app.clone(), "GET", &scene.path("/summary"), None).await;
    assert_eq!(shown["summary"], "Ada met Bea.");
    assert_eq!(shown["index"], 3);
    send(&scene, shown["revision"].as_str().unwrap(), "And now?").await;
    let next = &scene.fake.bodies()[3]["messages"];
    let summary = next
        .as_array()
        .unwrap()
        .iter()
        .position(|message| message["content"] == "[Summary: Ada met Bea.]")
        .expect("the next reply carries the summary");
    assert_eq!(next[summary]["role"], "system");
    assert!(summary > 0, "it goes below the main prompt");
}

#[tokio::test]
async fn the_reply_ends_before_its_summary_is_asked_for() {
    let slow = Answer::Stream {
        pieces: super::super::fake::reply(&["Slow ", "summary."], 0),
        pause: Duration::from_millis(300),
    };
    let answers = vec![quick(&["One."], 0), slow];
    let (scene, revision) = Scene::new("summary-after", answers).await;
    summaries(&scene, json!({"source": "main", "promptInterval": 2})).await;

    let events = scene
        .reply(json!({"revision": revision, "text": "Hi.", "model": MODEL}))
        .await;

    assert_eq!(done(&events)["index"], 2);
    assert!(
        memories(&scene).iter().all(Option::is_none),
        "the reply's stream ended while the summary was still being made"
    );
    let held = summarised(&scene).await;
    assert_eq!(held[1].as_deref(), Some("Slow summary."));
}

#[tokio::test]
async fn no_summary_is_made_while_the_source_is_not_main_or_the_summary_is_frozen() {
    let answers = vec![quick(&["One."], 0), quick(&["Two."], 0)];
    let (scene, revision) = Scene::new("summary-off", answers).await;
    summaries(&scene, json!({"promptInterval": 1})).await;

    let revision = send(&scene, &revision, "Hi.").await;
    summaries(&scene, json!({"source": "main", "memoryFrozen": true})).await;
    send(&scene, &revision, "Again.").await;
    tokio::time::sleep(Duration::from_millis(50)).await;

    assert_eq!(
        scene.fake.bodies().len(),
        2,
        "only the two replies were asked for"
    );
    assert!(memories(&scene).iter().all(Option::is_none));
}

#[tokio::test]
async fn a_summary_is_made_on_demand_written_by_hand_and_taken_back() {
    let answers = vec![quick(&["One."], 0), quick(&["Forced."], 0)];
    let (scene, revision) = Scene::new("summary-routes", answers).await;
    send(&scene, &revision, "Hi.").await;

    let (status, forced) = ask(
        scene.app.clone(),
        "POST",
        &scene.path(&format!("/summary?model={MODEL}")),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{forced}");
    assert_eq!(forced["summary"], "Forced.");
    assert_eq!(forced["index"], 1);

    let (status, written) = ask(
        scene.app.clone(),
        "PUT",
        &scene.path("/summary"),
        Some(json!({"revision": forced["revision"], "text": "By hand."})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{written}");
    assert_eq!(written["summary"], "By hand.");

    let revision = written["revision"].as_str().unwrap();
    let (status, restored) = ask(
        scene.app.clone(),
        "DELETE",
        &scene.path(&format!("/summary?revision={revision}")),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{restored}");
    assert_eq!(restored["summary"], Value::Null);
    let (status, shown) = ask(scene.app.clone(), "GET", &scene.path("/summary"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(shown["summary"], Value::Null);
    assert_eq!(memories(&scene), [None, None, None]);
}

#[tokio::test]
async fn a_swipe_of_the_reply_after_a_summary_still_carries_it() {
    let answers = vec![
        quick(&["One."], 0),
        quick(&["Ada met Bea."], 0),
        quick(&["Uno."], 0),
    ];
    let (scene, revision) = Scene::new("summary-swipe", answers).await;
    summaries(&scene, json!({"source": "main", "promptInterval": 2})).await;
    send(&scene, &revision, "Hi.").await;
    assert_eq!(summarised(&scene).await[1].as_deref(), Some("Ada met Bea."));

    let (_, shown) = ask(scene.app.clone(), "GET", &scene.path("/summary"), None).await;
    let events = scene
        .reply(json!({"revision": shown["revision"], "kind": "swipe", "model": MODEL}))
        .await;
    assert_eq!(done(&events)["swipe"], 1);

    let swiped = &scene.fake.bodies()[2]["messages"];
    assert!(
        swiped
            .as_array()
            .unwrap()
            .iter()
            .any(|message| message["content"] == "[Summary: Ada met Bea.]"),
        "the swipe is asked with the summary on the message before the reply"
    );
}

#[tokio::test]
async fn the_summary_macro_reads_the_latest_summary() {
    let answers = vec![quick(&["One."], 0), quick(&["More."], 0)];
    let (scene, revision) = Scene::new("summary-macro", answers).await;
    summaries(&scene, json!({"prompt": "Extend: {{summary}}"})).await;
    let revision = send(&scene, &revision, "Hi.").await;
    let (status, written) = ask(
        scene.app.clone(),
        "PUT",
        &scene.path("/summary"),
        Some(json!({"revision": revision, "text": "Ada met Bea."})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{written}");

    let (status, forced) = ask(
        scene.app.clone(),
        "POST",
        &scene.path(&format!("/summary?model={MODEL}")),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{forced}");
    assert_eq!(last_message(&scene, 1)["content"], "Extend: Ada met Bea.");
}
