use serde_json::{Value, json};
use taverne::store::settings::file::Settings;

use super::super::fake::{Answer, data, reply};
use super::super::{MODEL, QUICK, Scene, done, quick, streamed};

/// Turns on splitting marked reasoning out and sending it back in.
fn think_aloud(scene: &Scene) {
    let data = scene.fixture.data();
    let mut settings = Settings::read(&data).unwrap();
    settings.set(
        &["power_user", "reasoning"],
        json!({"auto_parse": true, "add_to_prompts": true, "max_additions": 1}),
    );
    settings.save(&data).unwrap();
}

fn reasoned(events: &[(String, Value)]) -> String {
    events
        .iter()
        .filter(|(name, _)| name == "reasoning")
        .map(|(_, data)| data["text"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn marked_reasoning_is_split_out_stored_and_sent_back_next_turn() {
    let answers = vec![
        quick(&["<thi", "nk>\nweigh", "ing it\n</thi", "nk>\n\nHello."], 0),
        quick(&["Fine."], 0),
    ];
    let (scene, revision) = Scene::new("reply-reasoning", answers).await;
    think_aloud(&scene);

    let events = scene
        .reply(json!({"revision": revision, "text": "Hi.", "model": MODEL}))
        .await;

    assert_eq!(reasoned(&events), "weighing it");
    assert_eq!(streamed(&events), "Hello.");
    let message = &done(&events)["message"];
    assert_eq!(message["mes"], "Hello.");
    assert_eq!(message["extra"]["reasoning"], "weighing it");
    assert_eq!(message["extra"]["reasoning_type"], "parsed");
    assert!(message["extra"]["reasoning_duration"].is_u64());

    let revision = done(&events)["revision"].as_str().unwrap().to_owned();
    let _events = scene
        .reply(json!({"revision": revision, "text": "And?", "model": MODEL}))
        .await;
    let sent = scene.fake.bodies()[1]["messages"]
        .as_array()
        .unwrap()
        .clone();
    assert!(
        sent.iter()
            .any(|message| message["content"] == "<think>\nweighing it\n</think>\n\nHello."),
        "{sent:?}"
    );
}

#[tokio::test]
async fn reasoning_the_model_sends_apart_is_stored_as_the_models() {
    let mut pieces = vec![data(
        &json!({"choices": [{"delta": {"reasoning": "pondering"}}]}),
    )];
    pieces.extend(reply(&["<think>\nnot mine\n</think>Hi."], 0));
    let answers = vec![Answer::Stream {
        pieces,
        pause: QUICK,
    }];
    let (scene, revision) = Scene::new("reply-reasoning-model", answers).await;
    think_aloud(&scene);

    let events = scene
        .reply(json!({"revision": revision, "text": "Hi.", "model": MODEL}))
        .await;

    let message = &done(&events)["message"];
    assert_eq!(message["extra"]["reasoning"], "pondering");
    assert_eq!(message["extra"]["reasoning_type"], "model");
    assert_eq!(message["mes"], "<think>\nnot mine\n</think>Hi.");
}

/// A stream of reasoning the model sends apart, then `texts`.
fn native(reasoning: &str, texts: &[&str]) -> Answer {
    let mut pieces = vec![data(
        &json!({"choices": [{"delta": {"reasoning": reasoning}}]}),
    )];
    pieces.extend(reply(texts, 0));
    Answer::Stream {
        pieces,
        pause: QUICK,
    }
}

#[tokio::test]
async fn continuing_open_reasoning_with_a_model_that_reasons_apart_keeps_the_answer_as_text() {
    let answers = vec![
        native("first half", &[]),
        native(" second half", &["Hello."]),
    ];
    let (scene, revision) = Scene::new("reply-reasoning-continue", answers).await;
    think_aloud(&scene);

    let events = scene
        .reply(json!({"revision": revision, "text": "Hi.", "model": MODEL}))
        .await;
    let first = done(&events);
    assert_eq!(first["message"]["mes"], "");
    assert_eq!(first["message"]["extra"]["reasoning"], "first half");

    let revision = first["revision"].as_str().unwrap().to_owned();
    let events = scene
        .reply(json!({"revision": revision, "kind": "continue", "text": "", "model": MODEL}))
        .await;

    assert_eq!(streamed(&events), "Hello.");
    let message = &done(&events)["message"];
    assert_eq!(message["mes"], "Hello.");
    assert_eq!(message["extra"]["reasoning"], "first half second half");
    assert_eq!(message["extra"]["reasoning_type"], "model");
}
