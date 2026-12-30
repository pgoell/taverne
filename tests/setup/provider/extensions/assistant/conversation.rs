use axum::http::StatusCode;
use serde_json::json;

use crate::{Fixture, ask};

#[tokio::test]
async fn a_saved_conversation_is_read_back_and_a_stale_save_is_refused() {
    let fixture = Fixture::new("assistant-conversation");
    let app = fixture.app();

    let (status, empty) = ask(app.clone(), "GET", "/api/assistant/conversation", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(empty, json!({"turns": [], "revision": ""}));

    let turns = json!([{"role": "user", "text": "Hi", "calls": [], "choices": []}]);
    let (status, saved) = ask(
        app.clone(),
        "PUT",
        "/api/assistant/conversation",
        Some(json!({"turns": turns, "base": ""})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let revision = saved["revision"].as_str().unwrap().to_owned();
    assert!(!revision.is_empty());

    let (_, read) = ask(app.clone(), "GET", "/api/assistant/conversation", None).await;
    assert_eq!(read["turns"], turns);
    assert_eq!(read["revision"], revision.as_str());

    let (status, refused) = ask(
        app.clone(),
        "PUT",
        "/api/assistant/conversation",
        Some(json!({"turns": [], "base": ""})),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "a device that read nothing cannot save over a newer conversation: {refused}"
    );

    let (status, _) = ask(
        app.clone(),
        "PUT",
        "/api/assistant/conversation",
        Some(json!({"turns": [], "base": revision})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let scoped_turns = json!([{"role": "user", "text": "Scoped", "calls": [], "choices": []}]);
    let (status, scoped_saved) = ask(
        app.clone(),
        "PUT",
        "/api/assistant/conversation?scope=card%3ABea%7Cchat%3ADock",
        Some(json!({"turns": scoped_turns, "base": ""})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{scoped_saved}");
    let (_, read_scoped) = ask(
        app.clone(),
        "GET",
        "/api/assistant/conversation?scope=card%3ABea%7Cchat%3ADock",
        None,
    )
    .await;
    assert_eq!(read_scoped["turns"], scoped_turns);
    let (_, read_other_scope) = ask(
        app.clone(),
        "GET",
        "/api/assistant/conversation?scope=world%3AHarbour",
        None,
    )
    .await;
    assert_eq!(read_other_scope["turns"], json!([]));
    let (_, read_global) = ask(app, "GET", "/api/assistant/conversation", None).await;
    assert_eq!(read_global["turns"], json!([]));
}
