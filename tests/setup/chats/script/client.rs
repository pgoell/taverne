use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::Value;
use taverne::format::chat::Header;
use tower::ServiceExt;

use super::{Scene, ended};
use crate::Fixture;

/// The ticket the `effect` event of a suspended run carries.
fn ticket(event: &Value) -> u64 {
    event["answer"].as_u64().expect("an answer ticket")
}

#[tokio::test]
async fn echo_asks_the_client_for_a_toast_and_hands_its_text_on() {
    let scene = Scene::new("script-echo").await;

    let events = scene.run("/echo severity=warning out of tea").await;

    assert_eq!(events[0].0, "effect", "{events:?}");
    assert_eq!(events[0].1["command"], "echo");
    assert_eq!(events[0].1["data"]["unnamed"], "out of tea");
    assert_eq!(events[0].1["data"]["named"]["severity"], "warning");
    assert_eq!(events[0].1["answer"], Value::Null);
    assert_eq!(ended(&events)["pipe"], "out of tea");
}

#[tokio::test]
async fn an_effect_names_the_command_it_is_registered_under_not_the_alias() {
    let scene = Scene::new("script-alias").await;

    let events = scene.run("/ding").await;

    assert_eq!(events[0].1["command"], "beep");
}

#[tokio::test]
async fn a_command_whose_value_only_the_client_knows_suspends_the_run() {
    let scene = Scene::new("script-input").await;

    let mut stream = scene.start("/input your name | /echo hello {{pipe}}").await;
    let (name, asked) = stream.next().await;
    assert_eq!(name, "effect");
    assert_eq!(asked["command"], "input");
    assert_eq!(asked["data"]["unnamed"], "your name");
    assert_eq!(
        scene.answer(ticket(&asked), "Ada").await,
        StatusCode::NO_CONTENT
    );

    let (_, toast) = stream.next().await;
    assert_eq!(toast["command"], "echo");
    assert_eq!(toast["data"]["unnamed"], "hello Ada");
    let (name, done) = stream.next().await;
    assert_eq!(name, "done");
    assert_eq!(done["pipe"], "hello Ada");
}

#[tokio::test]
async fn a_popup_hands_the_next_command_what_was_pressed() {
    let scene = Scene::new("script-popup").await;

    let mut stream = scene.start("/popup Really? | /pass {{pipe}}").await;
    let (_, asked) = stream.next().await;
    scene.answer(ticket(&asked), "1").await;

    let (name, done) = stream.next().await;
    assert_eq!(name, "done", "{done}");
    assert_eq!(done["pipe"], "1");
}

#[tokio::test]
async fn buttons_hands_the_next_command_the_label_that_was_pressed() {
    let scene = Scene::new("script-buttons").await;

    let mut stream = scene
        .start(r#"/buttons labels=["tea","coffee"] Which? | /pass {{pipe}}"#)
        .await;
    let (_, asked) = stream.next().await;
    assert_eq!(
        asked["data"]["named"]["labels"], r#"["tea","coffee"]"#,
        "{asked}"
    );
    scene.answer(ticket(&asked), "coffee").await;

    let (name, done) = stream.next().await;
    assert_eq!(name, "done", "{done}");
    assert_eq!(done["pipe"], "coffee");
}

#[tokio::test]
async fn an_answer_to_a_ticket_no_run_waits_on_is_not_found() {
    let scene = Scene::new("script-late-answer").await;

    let mut stream = scene.start("/input your name").await;
    let (_, asked) = stream.next().await;
    scene.answer(ticket(&asked), "Ada").await;

    assert_eq!(
        scene.answer(ticket(&asked), "Ada").await,
        StatusCode::NOT_FOUND
    );
    assert_eq!(scene.answer(404, "Ada").await, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn closing_the_stream_while_an_effect_waits_ends_the_run() {
    let scene = Scene::new("script-reader-left").await;

    let mut stream = scene
        .start("/input your name | /pass {{setvar::mood::warm}}")
        .await;
    let (name, asked) = stream.next().await;
    assert_eq!(name, "effect", "{asked}");
    drop(stream);

    assert!(
        scene.free().await,
        "the run went on holding the chat after its reader left"
    );
    assert_eq!(
        scene
            .file()
            .header()
            .and_then(Header::variables)
            .and_then(|variables| variables.get("mood").cloned()),
        None,
        "the command after the effect ran although the run was over"
    );
}

#[tokio::test]
async fn the_command_list_names_every_command_with_the_arguments_it_reads() {
    let fixture = Fixture::new("script-commands");
    let answer = fixture
        .app()
        .oneshot(
            Request::builder()
                .uri("/api/script/commands")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .expect("an answer");

    assert_eq!(answer.status(), StatusCode::OK);
    let bytes = answer
        .into_body()
        .collect()
        .await
        .expect("a body")
        .to_bytes();
    let listed: Vec<Value> = serde_json::from_slice(&bytes).expect("a list of commands");
    let named = |name: &str| {
        listed
            .iter()
            .find(|one| one["name"] == name)
            .unwrap_or_else(|| panic!("/{name} is registered"))
            .clone()
    };
    assert_eq!(named("prompt")["command"], "input");
    assert_eq!(named("echo")["takes_text"], true);
    let severity = named("echo")["named"]
        .as_array()
        .expect("echo reads named arguments")
        .iter()
        .find(|arg| arg["name"] == "severity")
        .expect("echo reads severity")
        .clone();
    assert_eq!(severity["kind"], "text");
    assert_eq!(severity["required"], false);
    assert_eq!(severity["values"][1], "warning");
    let sendas = named("sendas");
    let sendas: Vec<&str> = sendas["named"]
        .as_array()
        .expect("sendas reads named arguments")
        .iter()
        .filter_map(|arg| arg["name"].as_str())
        .collect();
    assert!(sendas.contains(&"name"), "{sendas:?}");
    let create = named("qr-create");
    let create: Vec<&str> = create["named"]
        .as_array()
        .expect("qr-create reads named arguments")
        .iter()
        .filter_map(|arg| arg["name"].as_str())
        .collect();
    assert!(create.contains(&"set"), "{create:?}");
    assert!(create.contains(&"label"), "{create:?}");
    assert!(create.contains(&"startup"), "{create:?}");
    let set = named("qr-create")["named"]
        .as_array()
        .expect("qr-create reads named arguments")
        .iter()
        .find(|arg| arg["name"] == "set")
        .expect("qr-create reads set")
        .clone();
    assert_eq!(set["required"], true);
    let startup = named("qr-create")["named"]
        .as_array()
        .expect("qr-create reads named arguments")
        .iter()
        .find(|arg| arg["name"] == "startup")
        .expect("qr-create reads startup")
        .clone();
    assert_eq!(startup["kind"], "bool");
    assert_eq!(startup["values"][0], "true");
    let names: Vec<&str> = listed
        .iter()
        .map(|one| one["name"].as_str().expect("a name"))
        .collect();
    let mut sorted = names.clone();
    sorted.sort_unstable();
    assert_eq!(names, sorted, "the list is sorted for completion");
}
