use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

use super::{BEA, bea, raw, route, start};
use crate::{Fixture, ask};

/// The page of a chat, as JSON.
async fn page(fixture: &Fixture, chat: &str) -> Value {
    let (status, body, _) = raw(fixture, &route(BEA, &chat.replace('#', "%23"), "")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    serde_json::from_str(&body).expect("the page is JSON")
}

#[tokio::test]
async fn branches_at_a_message_on_another_swipe() {
    let fixture = Fixture::new("chats-branch");
    bea(&fixture);
    let (chat, revision) = start(&fixture, BEA, json!({"name": "Tea"})).await;

    let (status, body) = ask(
        fixture.app(),
        "POST",
        &route(BEA, &chat, "/messages/0/branches"),
        Some(json!({"revision": revision, "swipe": 2})),
    )
    .await;

    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["name"], "Tea - Branch #1");
    let branch = page(&fixture, "Tea - Branch #1").await;
    assert_eq!(branch["revision"], body["revision"]);
    assert_eq!(branch["header"]["chat_metadata"]["main_chat"], "Tea");
    assert_eq!(branch["messages"][0]["mes"], "Oh, it's you.");
    let parent = page(&fixture, &chat).await;
    assert_eq!(parent["revision"], body["parent_revision"]);
    assert_eq!(
        parent["messages"][0]["extra"]["branches"],
        json!(["Tea - Branch #1"])
    );
}

#[tokio::test]
async fn checkpoints_a_message_under_a_name() {
    let fixture = Fixture::new("chats-checkpoint");
    bea(&fixture);
    let (chat, revision) = start(&fixture, BEA, json!({"name": "Tea"})).await;
    let path = route(BEA, &chat, "/messages/0/checkpoint");

    let (status, body) = ask(
        fixture.app(),
        "POST",
        &path,
        Some(json!({"revision": revision, "name": ""})),
    )
    .await;

    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["name"], "Tea - Checkpoint #1");
    let checkpoint = page(&fixture, "Tea - Checkpoint #1").await;
    assert_eq!(checkpoint["header"]["chat_metadata"]["main_chat"], "Tea");
    let parent = page(&fixture, &chat).await;
    assert_eq!(
        parent["messages"][0]["extra"]["bookmark_link"],
        "Tea - Checkpoint #1"
    );

    let (status, again) = ask(
        fixture.app(),
        "POST",
        &path,
        Some(json!({"revision": revision, "name": "Other"})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{again}");
    let (status, taken) = ask(
        fixture.app(),
        "POST",
        &path,
        Some(json!({"revision": body["parent_revision"], "name": "Tea"})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{taken}");
    let (status, missing) = ask(
        fixture.app(),
        "POST",
        &route(BEA, &chat, "/messages/5/checkpoint"),
        Some(json!({"revision": body["parent_revision"]})),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{missing}");
}

/// Sends `body` as a chat file of type `kind` to import into [`BEA`].
async fn import(fixture: &Fixture, kind: &str, body: &str) -> (StatusCode, Value) {
    let answer = fixture
        .app()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/characters/{BEA}/imports"))
                .header(header::CONTENT_TYPE, kind)
                .body(Body::from(body.to_owned()))
                .unwrap(),
        )
        .await
        .expect("an answer");
    let status = answer.status();
    let bytes = answer.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).expect("a JSON answer"),
    )
}

#[tokio::test]
async fn imports_a_file_under_the_cards_name() {
    let fixture = Fixture::new("chats-import");
    bea(&fixture);
    let agnai = r#"{"messages":[{"msg":"Hello.","characterId":"c"},{"msg":"Hi.","userId":"u"}]}"#;

    let (status, body) = import(&fixture, "application/json", agnai).await;

    assert_eq!(status, StatusCode::CREATED, "{body}");
    let name = body["names"][0].as_str().expect("a name");
    assert!(
        name.starts_with("Bea - ") && name.ends_with(" imported"),
        "{name}"
    );
    let imported = page(&fixture, name).await;
    assert_eq!(imported["messages"][0]["name"], BEA);
    assert_eq!(imported["messages"][0]["mes"], "Hello.");
    assert_eq!(imported["messages"][1]["is_user"], true);

    let (status, refused) = import(&fixture, "application/jsonl", "{\"mes\":1}").await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let (status, refused) = import(&fixture, "text/plain", agnai).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
}

#[tokio::test]
async fn a_folder_without_settings_imports_under_the_name_user() {
    let fixture = Fixture::new("chats-import-bare");
    bea(&fixture);
    std::fs::remove_file(fixture.data().settings()).expect("the settings go");
    let ooba = r#"{"data_visible":[["Hi.","Hello."]]}"#;

    let (status, body) = import(&fixture, "application/json", ooba).await;

    assert_eq!(status, StatusCode::CREATED, "{body}");
    let imported = page(&fixture, body["names"][0].as_str().expect("a name")).await;
    assert_eq!(imported["messages"][0]["name"], "User");
}

#[tokio::test]
async fn imports_a_chat_longer_than_axums_default_limit() {
    let fixture = Fixture::new("chats-import-long");
    bea(&fixture);
    let line = format!(
        r#"{{"name":"Bea","is_user":false,"mes":"{}"}}"#,
        "x".repeat(1024)
    );
    let mut chat = r#"{"user_name":"User","character_name":"Bea","chat_metadata":{}}"#.to_owned();
    for _ in 0..3 * 1024 {
        chat.push('\n');
        chat.push_str(&line);
    }

    let (status, body) = import(&fixture, "application/jsonl", &chat).await;

    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(
        page(&fixture, body["names"][0].as_str().unwrap()).await["total"],
        3 * 1024
    );
}
