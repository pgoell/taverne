//! Replies in a data folder SillyTavern never ran on.

use axum::http::StatusCode;
use serde_json::json;

use super::super::{MODEL, Scene, quick};
use crate::ask;

#[tokio::test]
async fn a_data_folder_without_settings_asks_for_a_preset_rather_than_failing() {
    let (scene, revision) = Scene::new("reply-no-settings", vec![quick(&["Hi."], 0)]).await;
    std::fs::remove_file(scene.fixture.data().settings()).unwrap();

    let (status, body) = ask(
        scene.app.clone(),
        "POST",
        &scene.path("/reply"),
        Some(json!({"revision": revision, "text": "Hi, Bea.", "model": MODEL})),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["error"]["code"], "bad_request");
}
