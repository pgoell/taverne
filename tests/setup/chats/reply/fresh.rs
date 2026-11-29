//! Replies in a data folder SillyTavern never ran on.

use axum::http::StatusCode;
use serde_json::json;

use super::{MODEL, Scene, quick};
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

#[tokio::test]
async fn a_settings_change_leaves_a_folder_without_settings_without_them() {
    let (scene, _) = Scene::new("fresh-settings-change", vec![]).await;
    let settings = scene.fixture.data().settings();
    std::fs::remove_file(&settings).unwrap();

    let (status, body) = ask(
        scene.app.clone(),
        "PUT",
        "/api/presets/chat-completion/active",
        Some(json!({"name": "Default"})),
    )
    .await;

    assert!(!status.is_success(), "{status} {body}");
    assert!(!settings.exists());
}
