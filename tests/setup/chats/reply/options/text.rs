//! Replies from a text completion server, which the settings select with
//! `main_api` set to `textgenerationwebui`: each kind of turn, what its
//! prompt ends with, and what the chat keeps of the reply.

use axum::http::StatusCode;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use taverne::store::data_dir::Kind;
use taverne::store::settings::file::Settings;
use tower::ServiceExt;

use super::super::fake::{Answer, data};
use super::super::{QUICK, Scene, done, events, posted, streamed};
use crate::{ask, write_json};

/// A completion streamed as `texts`, each its own chunk.
fn completion(texts: &[&str]) -> Answer {
    let mut pieces: Vec<String> = texts
        .iter()
        .map(|text| data(&json!({"choices": [{"index": 0, "text": text}]})))
        .collect();
    pieces.push(data(&json!({
        "choices": [{"index": 0, "text": "", "finish_reason": "stop"}],
        "usage": {"prompt_tokens": 80, "completion_tokens": 6},
    })));
    pieces.push("data: [DONE]\n\n".to_owned());
    Answer::Stream {
        pieces,
        pause: QUICK,
    }
}

/// A chat whose settings point at a llama.cpp server played by the fake.
async fn scene(label: &str, answers: Vec<Answer>) -> (Scene, String) {
    let (scene, revision) = Scene::new(label, answers).await;
    let data = scene.fixture.data();
    let mut settings = Settings::read(&data).unwrap();
    settings.set(&["main_api"], json!("textgenerationwebui"));
    settings.set(
        &["textgenerationwebui_settings"],
        json!({
            "type": "llamacpp",
            "server_urls": {"llamacpp": scene.fake.base.clone()},
            "llamacpp_model": "local.gguf",
            "temp": 0.9,
            "rep_pen": 1.1,
        }),
    );
    settings.set(
        &["power_user", "context"],
        json!({
            "name": "Default",
            "story_string": "{{#if description}}{{description}}\n{{/if}}{{#if persona}}{{persona}}\n{{/if}}{{trim}}",
            "names_as_stop_strings": true,
        }),
    );
    settings.save(&data).unwrap();
    (scene, revision)
}

/// The prompt the fake was sent the `nth` time it was asked.
fn prompt(scene: &Scene, nth: usize) -> String {
    scene.fake.bodies()[nth]["prompt"]
        .as_str()
        .expect("a text completion body")
        .to_owned()
}

#[tokio::test]
async fn a_sent_message_is_answered_by_the_text_completion_server_and_kept() {
    let (scene, revision) = scene(
        "reply-text-send",
        vec![completion(&[" Fine, ", "thanks.\nAda Lovelace: And you?"])],
    )
    .await;

    let events = scene
        .reply(json!({"revision": revision, "text": "How are you?"}))
        .await;

    assert_eq!(streamed(&events), " Fine, thanks.");
    let done = done(&events);
    assert_eq!(done["finish"], "stop", "{done}");
    assert_eq!(
        scene.texts(),
        ["Hello, Ada Lovelace.", "How are you?", "Fine, thanks."]
    );
    assert_eq!(done["message"]["extra"]["api"], "llamacpp");
    assert_eq!(done["message"]["extra"]["model"], "local.gguf");
    let body = &scene.fake.bodies()[0];
    assert_eq!(body["model"], "local.gguf");
    assert_eq!(body["temperature"], 0.9);
    assert_eq!(body["repeat_penalty"], 1.1);
    assert_eq!(body.get("messages"), None);
    let sent = prompt(&scene, 0);
    assert!(
        sent.ends_with("Bea: Hello, Ada Lovelace.\nAda Lovelace: How are you?\nBea:"),
        "{sent}"
    );
    let stops: Vec<&str> = body["stop"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(stops.contains(&"\nAda Lovelace:"), "{stops:?}");
}

#[tokio::test]
async fn a_continued_message_goes_on_from_its_own_text_without_a_postfix() {
    let (scene, revision) = scene(
        "reply-text-continue",
        vec![completion(&[" How ", "are you?"])],
    )
    .await;

    let events = scene
        .reply(json!({"revision": revision, "kind": "continue"}))
        .await;

    let done = done(&events);
    assert_eq!(done["index"], 0, "{done}");
    assert_eq!(scene.texts(), ["Hello, Ada Lovelace. How are you?"]);
    let sent = prompt(&scene, 0);
    assert!(sent.ends_with("Bea: Hello, Ada Lovelace."), "{sent}");
}

#[tokio::test]
async fn an_impersonation_writes_as_the_user_and_keeps_nothing() {
    let (scene, revision) = scene(
        "reply-text-impersonate",
        vec![completion(&[" Hi, Bea.", "\nBea: Hello again."])],
    )
    .await;

    let events = scene
        .reply(json!({"revision": revision, "kind": "impersonate"}))
        .await;

    let done = done(&events);
    assert_eq!(done["text"], "Hi, Bea.", "{done}");
    assert_eq!(done["index"], Value::Null);
    assert_eq!(done["revision"], json!(revision));
    assert_eq!(scene.texts(), ["Hello, Ada Lovelace."]);
    let sent = prompt(&scene, 0);
    assert!(
        sent.ends_with("Bea: Hello, Ada Lovelace.\nAda Lovelace:"),
        "{sent}"
    );
}

#[tokio::test]
async fn a_quiet_reply_answers_the_instruction_at_the_end_and_keeps_neither() {
    let (scene, revision) = scene(
        "reply-text-quiet",
        vec![completion(&["Bea greets Ada and stops mid"])],
    )
    .await;
    let asked = json!({
        "revision": revision,
        "kind": "quiet",
        "text": "Sum up the chat with {{char}} in one line.",
    });

    let (status, shown) = ask(
        scene.app.clone(),
        "POST",
        &scene.path("/reply/prompt"),
        Some(asked.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    assert_eq!(shown["messages"], json!([]));
    assert_eq!(shown["model"], "local.gguf");
    let dry = shown["text"].as_str().unwrap().to_owned();
    assert!(
        shown["stops"]
            .as_array()
            .is_some_and(|stops| !stops.is_empty())
    );

    let events = scene.reply(asked).await;

    let done = done(&events);
    assert_eq!(done["text"], "Bea greets Ada and stops mid", "{done}");
    assert_eq!(done["index"], Value::Null);
    assert_eq!(scene.texts(), ["Hello, Ada Lovelace."]);
    let sent = prompt(&scene, 0);
    assert_eq!(sent, dry, "the dry run shows the prompt the real run sends");
    assert!(
        sent.ends_with("Bea: Hello, Ada Lovelace.\nSum up the chat with Bea in one line."),
        "{sent}"
    );
}

#[tokio::test]
async fn the_system_prompt_and_preset_picked_are_what_the_server_is_asked_with() {
    let (scene, revision) = scene(
        "reply-text-picked",
        vec![completion(&["Fine, ", "thanks."])],
    )
    .await;
    let data = scene.fixture.data();
    write_json(
        &data,
        Kind::Context,
        "Story",
        &json!({"story_string": "{{system}}", "chat_start": "***"}),
    );
    write_json(
        &data,
        Kind::Sysprompt,
        "Roleplay",
        &json!({"name": "Roleplay", "content": "Write one reply as {{char}}, in the third person."}),
    );
    write_json(
        &data,
        Kind::TextGenSettings,
        "Hot",
        &json!({"temp": 1.35, "top_p": 0.4, "rep_pen": 1.05}),
    );
    let (status, shown) = ask(
        scene.app.clone(),
        "PUT",
        "/api/connection/text",
        Some(json!({
            "context": "Story",
            "sysprompt": "Roleplay",
            "sysprompt_on": true,
            "preset": "Hot",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{shown}");

    let events = scene
        .reply(json!({"revision": revision, "text": "How are you?"}))
        .await;

    assert_eq!(streamed(&events), "Fine, thanks.");
    let sent = prompt(&scene, 0);
    assert!(
        sent.starts_with("Write one reply as Bea, in the third person."),
        "the system prompt picked opens the prompt: {sent}"
    );
    let body = &scene.fake.bodies()[0];
    assert_eq!(
        body["temperature"], 1.35,
        "the preset picked sets the samplers: {body}"
    );
    assert_eq!(body["top_p"], 0.4);
    assert_eq!(body["repeat_penalty"], 1.05);
}

async fn piped(scene: &Scene, script: &str) -> Value {
    let answer = scene
        .app
        .clone()
        .oneshot(posted(&scene.path("/script"), &json!({"script": script})))
        .await
        .unwrap();
    assert_eq!(answer.status(), StatusCode::OK);
    let bytes = answer.into_body().collect().await.unwrap().to_bytes();
    let events = events(std::str::from_utf8(&bytes).unwrap());
    events.last().expect("an event").1["pipe"].clone()
}

#[tokio::test]
async fn a_scripts_reply_length_and_stop_strings_reach_the_text_completion_server() {
    for (label, command) in [("gen", "/gen"), ("sysgen", "/sysgen return=pipe")] {
        let (scene, _revision) = scene(
            &format!("reply-text-{label}"),
            vec![completion(&["A lamp. EN", "OUGH and a chair."])],
        )
        .await;

        let script = format!(r#"{command} length=64 stop=["ENOUGH"] Describe the room"#);
        let pipe = piped(&scene, &script).await;

        assert_eq!(pipe, "A lamp.", "{command}");
        let body = &scene.fake.bodies()[0];
        assert_eq!(body["max_tokens"], 64, "{command}: {body}");
        let stops = body["stop"].as_array().unwrap();
        assert!(stops.contains(&json!("ENOUGH")), "{command}: {stops:?}");
        assert!(
            stops.contains(&json!("\nAda Lovelace:")),
            "the preset's own stop strings stay: {stops:?}"
        );
    }
}

#[tokio::test]
async fn a_summary_keeps_to_its_own_reply_length_on_a_text_completion_server() {
    let (scene, revision) = scene(
        "reply-text-summary",
        vec![completion(&["Fine."]), completion(&["Ada met Bea."])],
    )
    .await;
    let (status, body) = ask(
        scene.app.clone(),
        "PUT",
        "/api/summary/settings",
        Some(json!({"overrideResponseLength": 77})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    scene
        .reply(json!({"revision": revision, "text": "How are you?"}))
        .await;

    let (status, shown) = ask(
        scene.app.clone(),
        "POST",
        &scene.path("/summary"),
        Some(json!({})),
    )
    .await;

    assert_eq!(status, StatusCode::OK, "{shown}");
    assert_eq!(shown["summary"], "Ada met Bea.");
    assert_eq!(scene.fake.bodies()[1]["max_tokens"], 77);
}
