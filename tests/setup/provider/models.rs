use axum::http::StatusCode;
use serde_json::{Value, json};
use taverne::api::app::router;
use taverne::api::guard::Hosts;
use taverne::api::state::Shared;
use taverne::provider::chat::openrouter::client::KEY_VAR;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::{Fixture, get, put};

/// A server of this machine's own that answers `status` and `body` to whatever
/// is asked of it, so that no test reaches OpenRouter. Answers the API root to
/// point the app at.
async fn stub(status: u16, body: String) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let base = format!(
        "http://{}/api/v1",
        listener.local_addr().expect("an address")
    );
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut read = [0u8; 4096];
            drop(socket.read(&mut read).await);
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

async fn store_key(fixture: &Fixture) {
    let sent = json!({"key": "sk-or-v1-test"});
    let (status, body) = put(fixture.app(), "/api/keys/openrouter", sent).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

fn catalog() -> Value {
    json!({"data": [
        {
            "id": "openai/gpt-4o-mini",
            "name": "OpenAI: GPT-4o-mini",
            "context_length": 128_000,
            "pricing": {"prompt": "0.00000015", "completion": "0.0000006", "image": "0"},
            "architecture": {"input_modalities": ["text", "image"]},
        },
        {"id": "a/model-with-gaps", "name": "Gaps", "context_length": null, "pricing": {}},
    ]})
}

#[tokio::test]
async fn lists_the_models_the_provider_offers() {
    let fixture = Fixture::new("models-list");
    store_key(&fixture).await;
    let base = stub(200, catalog().to_string()).await;

    let (status, body) = get(fixture.app_asking(&base), "/api/models").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({"models": [
            {
                "id": "openai/gpt-4o-mini",
                "name": "OpenAI: GPT-4o-mini",
                "context_length": 128_000,
                "prompt_price": 0.000_000_15,
                "completion_price": 0.000_000_6,
                "inputs": ["image"],
            },
            {
                "id": "a/model-with-gaps",
                "name": "Gaps",
                "context_length": 0,
                "prompt_price": 0.0,
                "completion_price": 0.0,
                "inputs": [],
            },
        ]})
    );
}

#[tokio::test]
async fn a_provider_that_turns_the_request_down_answers_upstream() {
    let fixture = Fixture::new("models-refused");
    store_key(&fixture).await;
    let refusal = json!({"error": {"code": 401, "message": "No auth credentials"}});
    let base = stub(401, refusal.to_string()).await;

    let (status, body) = get(fixture.app_asking(&base), "/api/models").await;

    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert_eq!(body["error"]["code"], "upstream");
    assert!(
        body["error"]["message"]
            .as_str()
            .expect("a message")
            .contains("API key"),
        "{body}"
    );
}

#[tokio::test]
async fn a_provider_with_no_key_asks_for_one_rather_than_failing() {
    let fixture = Fixture::new("models-no-key");
    let shared = Shared::new(fixture.data(), "http://127.0.0.1:1/api/v1").with_key_env([]);

    let (status, body) = get(router(shared, Hosts::default()), "/api/models").await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "bad_request");
    assert!(
        body["error"]["message"]
            .as_str()
            .expect("a message")
            .contains(KEY_VAR),
        "{body}"
    );
}
