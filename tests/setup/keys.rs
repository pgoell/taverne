use std::fs;

use axum::http::StatusCode;
use serde_json::{Value, json};
use taverne::provider::openrouter::client::KEY_VAR;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::{Fixture, delete, get, put};

/// A made-up key, long enough for the hint to show its end.
const STORED: &str = "sk-or-v1-made-up-for-tests-xyz";

/// Another made-up key, for the environment.
const FROM_ENV: &str = "sk-or-v1-made-up-environment-env";

fn without_env_key() {
    // SAFETY: nextest runs each test in a process of its own, so no thread reads it.
    unsafe { std::env::remove_var(KEY_VAR) };
}

fn with_env_key() {
    // SAFETY: as in `without_env_key`.
    unsafe { std::env::set_var(KEY_VAR, FROM_ENV) };
}

/// A model list of this machine's own that answers only a request signed with
/// `key`, and 401 to any other, so a test sees which key went out without
/// reaching OpenRouter. Answers the API root to point the app at.
async fn provider_taking(key: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let base = format!(
        "http://{}/api/v1",
        listener.local_addr().expect("an address")
    );
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut read = vec![0u8; 8192];
            let length = socket.read(&mut read).await.unwrap_or(0);
            let request = String::from_utf8_lossy(&read[..length]).to_lowercase();
            let signed = request.contains(&format!("authorization: bearer {key}"));
            let (status, body) = if signed {
                (200, json!({"data": [{"id": "a/model", "name": "A"}]}))
            } else {
                (401, json!({"error": {"code": 401, "message": "No auth"}}))
            };
            let body = body.to_string();
            let answer = format!(
                "HTTP/1.1 {status} -\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            drop(socket.write_all(answer.as_bytes()).await);
            drop(socket.shutdown().await);
        }
    });
    base
}

fn secrets_file(fixture: &Fixture) -> Value {
    let text = fs::read_to_string(fixture.data().secrets()).expect("secrets.json is there");
    serde_json::from_str(&text).expect("secrets.json is JSON")
}

#[tokio::test]
async fn a_server_with_no_key_says_so() {
    without_env_key();
    let fixture = Fixture::new("keys-none");

    let (status, body) = get(fixture.app(), "/api/keys/openrouter").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({"origin": null, "hint": null}));
}

#[tokio::test]
async fn a_key_set_from_the_frontend_is_kept_in_secrets_json_and_never_shown() {
    without_env_key();
    let fixture = Fixture::new("keys-set");

    let (status, body) = put(
        fixture.app(),
        "/api/keys/openrouter",
        json!({"key": format!("  {STORED}\n")}),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({"origin": "stored", "hint": "*******xyz"}));
    let file = secrets_file(&fixture);
    let entries = file["api_key_openrouter"].as_array().expect("a list");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["value"], STORED);
    assert_eq!(entries[0]["active"], true);
    assert_eq!(entries[0]["label"], "taverne");
    let (_, shown) = get(fixture.app(), "/api/keys/openrouter").await;
    assert_eq!(shown, body);
    assert!(!shown.to_string().contains(STORED));
}

#[tokio::test]
async fn the_model_list_is_asked_with_the_stored_key() {
    without_env_key();
    let fixture = Fixture::new("keys-models");
    let base = provider_taking(STORED).await;
    put(
        fixture.app(),
        "/api/keys/openrouter",
        json!({"key": STORED}),
    )
    .await;

    let (status, body) = get(fixture.app_asking(&base), "/api/models").await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["models"][0]["id"], "a/model");
}

#[tokio::test]
async fn the_environment_variable_overrides_the_stored_key() {
    with_env_key();
    let fixture = Fixture::new("keys-env");
    let base = provider_taking(FROM_ENV).await;

    let (_, set) = put(
        fixture.app(),
        "/api/keys/openrouter",
        json!({"key": STORED}),
    )
    .await;
    let (status, _) = get(fixture.app_asking(&base), "/api/models").await;

    assert_eq!(set, json!({"origin": "environment", "hint": "*******env"}));
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn clearing_the_key_goes_back_to_the_one_before() {
    without_env_key();
    let fixture = Fixture::new("keys-clear");
    let app = || fixture.app();
    put(
        app(),
        "/api/keys/openrouter",
        json!({"key": "sk-or-v1-first-abc"}),
    )
    .await;
    put(app(), "/api/keys/openrouter", json!({"key": STORED})).await;

    let (status, back) = delete(app(), "/api/keys/openrouter").await;
    let (_, gone) = delete(app(), "/api/keys/openrouter").await;
    let (_, again) = delete(app(), "/api/keys/openrouter").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(back, json!({"origin": "stored", "hint": "*******abc"}));
    assert_eq!(gone, json!({"origin": null, "hint": null}));
    assert_eq!(again, gone);
    assert_eq!(secrets_file(&fixture), json!({}));
}

#[tokio::test]
async fn an_empty_key_is_refused() {
    without_env_key();
    let fixture = Fixture::new("keys-empty");

    let (status, body) = put(fixture.app(), "/api/keys/openrouter", json!({"key": "  "})).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "bad_request");
    assert!(!fixture.data().secrets().exists());
}
