//! A drawn background: the chat shown on it, and the name it is kept under.

use axum::http::StatusCode;
use serde_json::{Value, json};
use taverne::store::data_dir::Kind;

use super::{PNG, Scene, drawn_of, quiet_then_picture};
use crate::chats::reply::fake::{Answer, reply};

/// The first bytes of a JPEG, for a model that answers with one instead.
const JPEG: &[u8] = &[
    0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, 0x4a, 0x46, 0x49, 0x46, 0x00, 0x01, 0x01, 0x00, 0x00, 0x01,
];

#[tokio::test]
async fn a_background_picture_becomes_the_chats_background() {
    let answers = quiet_then_picture("a hall of engines, night");
    let scene = Scene::new("sd-background", answers).await;

    let (status, body) = scene.draw(json!({"mode": "background"})).await;

    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["index"], Value::Null, "a background is no message");
    assert_eq!(
        scene.file().len(),
        1,
        "the chat keeps its greeting and gains nothing",
    );
    let name = body["background"].as_str().expect("a background name");
    let path = scene
        .fixture
        .data()
        .file(Kind::Backgrounds, &[name])
        .expect("a background path");
    assert_eq!(std::fs::read(path).expect("the file"), PNG);
    let file = scene.file();
    let metadata = file
        .header()
        .and_then(taverne::format::chat::Header::metadata)
        .expect("the chat metadata");
    assert_eq!(
        metadata["custom_background"],
        Value::from(format!("url(\"backgrounds/{name}\")")),
        "the chat is shown on it, as SillyTavern locks a background",
    );
}

#[tokio::test]
async fn a_background_is_named_by_the_format_its_bytes_are() {
    let answers = vec![
        Answer::Body(200, drawn_of(JPEG)),
        Answer::Stream {
            pieces: reply(&["a hall of engines, night"], 0),
            pause: std::time::Duration::from_millis(1),
        },
        Answer::Body(200, drawn_of(JPEG)),
    ];
    let scene = Scene::new("sd-background-jpeg", answers).await;

    let (status, body) = scene
        .draw(json!({"mode": "free", "text": "a hall of engines"}))
        .await;

    assert_eq!(status, StatusCode::CREATED, "{body}");
    let message = body["url"].as_str().expect("the message's picture");
    assert!(message.ends_with(".jpg"), "{message}");
    let (status, body) = scene.draw(json!({"mode": "background"})).await;

    assert_eq!(status, StatusCode::CREATED, "{body}");
    let name = body["background"].as_str().expect("a background name");
    assert!(
        name.ends_with(".jpg"),
        "a background is named by what its bytes are, as the message's picture is: {name}"
    );
    let path = scene
        .fixture
        .data()
        .file(Kind::Backgrounds, &[name])
        .expect("a background path");
    assert_eq!(std::fs::read(path).expect("the file"), JPEG);
}
