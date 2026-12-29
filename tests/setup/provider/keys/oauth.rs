use std::collections::HashMap;
use std::fs;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use taverne::api::app::router;
use taverne::api::guard::Hosts;
use taverne::api::state::Shared;
use taverne::provider::chat::openrouter::client::KEY_VAR;
use taverne::provider::chat::openrouter::oauth::challenge_of;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tower::ServiceExt;

use crate::{Fixture, get};

const MINTED_KEY: &str = "sk-or-v1-minted-oauth-secret-987";
const ENV_KEY: &str = "sk-or-v1-env-override-secret-env";

fn without_env_key() {
    // SAFETY: nextest runs each test in a process of its own, so no thread reads it.
    unsafe { std::env::remove_var(KEY_VAR) };
}

fn with_env_key() {
    // SAFETY: as in `without_env_key`.
    unsafe { std::env::set_var(KEY_VAR, ENV_KEY) };
}

struct Recorded {
    path: String,
    body: Value,
}

struct FakeOpenRouter {
    base: String,
    calls: Arc<Mutex<Vec<Recorded>>>,
}

impl FakeOpenRouter {
    async fn start(status: u16, reply: Value) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let base = format!(
            "http://{}/api/v1",
            listener.local_addr().expect("an address")
        );
        let calls = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&calls);
        let body_text = reply.to_string();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let raw = read_http_request(&mut socket).await;
                if let Some((head, body)) = raw.split_once("\r\n\r\n") {
                    let path = head
                        .lines()
                        .next()
                        .and_then(|line| line.split_whitespace().nth(1))
                        .unwrap_or_default()
                        .to_owned();
                    let parsed = serde_json::from_str(body).unwrap_or(Value::Null);
                    recorded
                        .lock()
                        .expect("recorded calls")
                        .push(Recorded { path, body: parsed });
                }
                let answer = format!(
                    "HTTP/1.1 {status} -\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body_text}",
                    body_text.len()
                );
                drop(socket.write_all(answer.as_bytes()).await);
                drop(socket.shutdown().await);
            }
        });
        Self { base, calls }
    }

    fn calls(&self) -> Vec<(String, Value)> {
        self.calls
            .lock()
            .expect("recorded calls")
            .iter()
            .map(|call| (call.path.clone(), call.body.clone()))
            .collect()
    }
}

async fn read_http_request(socket: &mut tokio::net::TcpStream) -> String {
    let mut raw = Vec::new();
    let mut buf = [0u8; 4096];
    while let Ok(n) = socket.read(&mut buf).await {
        if n == 0 {
            break;
        }
        raw.extend_from_slice(&buf[..n]);
        let Some(end) = raw.windows(4).position(|window| window == b"\r\n\r\n") else {
            continue;
        };
        let head = String::from_utf8_lossy(&raw[..end]);
        let expected_len: usize = head
            .lines()
            .filter_map(|line| line.split_once(':'))
            .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
            .and_then(|(_, val)| val.trim().parse().ok())
            .unwrap_or(0);
        if raw.len() >= end + 4 + expected_len {
            break;
        }
    }
    String::from_utf8_lossy(&raw).into_owned()
}

async fn post_with_headers(
    app: Router,
    path: &str,
    headers: &[(&str, &str)],
    payload: Value,
) -> (StatusCode, Value) {
    let mut builder = Request::builder()
        .method("POST")
        .uri(path)
        .header(header::CONTENT_TYPE, "application/json");
    for (name, value) in headers {
        builder = builder.header(*name, *value);
    }
    let response = app
        .oneshot(
            builder
                .body(Body::from(payload.to_string()))
                .expect("request"),
        )
        .await
        .expect("response");
    let status = response.status();
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes();
    (status, serde_json::from_slice(&bytes).expect("json"))
}

fn query_params(url: &str) -> HashMap<String, String> {
    let query = url.split_once('?').map_or("", |(_, q)| q);
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect()
}

fn secrets_file(fixture: &Fixture) -> Value {
    let text = fs::read_to_string(fixture.data().secrets()).expect("secrets.json is there");
    serde_json::from_str(&text).expect("secrets.json is JSON")
}

#[tokio::test]
async fn pkce_flow_verifies_s256_and_saves_key_server_side_without_exposing_it() {
    without_env_key();
    let fixture = Fixture::new("oauth-happy");
    let fake = FakeOpenRouter::start(200, json!({"key": MINTED_KEY})).await;
    let app = fixture.app_asking(&fake.base);

    let (status, started) = post_with_headers(
        app.clone(),
        "/api/keys/openrouter/oauth/start",
        &[
            ("host", "localhost:5173"),
            ("origin", "http://localhost:5173"),
            ("sec-fetch-site", "same-origin"),
        ],
        json!({"callback_url": "http://localhost:5173/settings?section=connection"}),
    )
    .await;

    assert_eq!(status, StatusCode::OK, "{started}");
    let authorize_url = started["authorize_url"].as_str().expect("authorize_url");
    assert!(authorize_url.starts_with("https://openrouter.ai/auth?"));
    let params = query_params(authorize_url);
    assert_eq!(
        params.get("callback_url").map(String::as_str),
        Some("http%3A%2F%2Flocalhost%3A5173%2Fsettings%3Fsection%3Dconnection")
    );
    assert_eq!(
        params.get("code_challenge_method").map(String::as_str),
        Some("S256")
    );
    let challenge = params.get("code_challenge").expect("code_challenge");
    let state = params.get("state").expect("state");
    assert!(!authorize_url.contains("code_verifier"));

    let (status, exchanged) = post_with_headers(
        app.clone(),
        "/api/keys/openrouter/oauth/exchange",
        &[
            ("host", "localhost:5173"),
            ("origin", "http://localhost:5173"),
            ("sec-fetch-site", "same-origin"),
        ],
        json!({"code": "auth_code_123", "state": state}),
    )
    .await;

    assert_eq!(status, StatusCode::OK, "{exchanged}");
    assert_eq!(exchanged["origin"], "stored");
    assert_eq!(exchanged["hint"], "*******987");
    assert!(!exchanged.to_string().contains(MINTED_KEY));

    let calls = fake.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "/api/v1/auth/keys");
    assert_eq!(calls[0].1["code"], "auth_code_123");
    assert_eq!(calls[0].1["code_challenge_method"], "S256");
    let verifier = calls[0].1["code_verifier"]
        .as_str()
        .expect("code_verifier sent to OpenRouter");
    assert_eq!(challenge_of(verifier), *challenge);

    let file = secrets_file(&fixture);
    let entries = file["api_key_openrouter"].as_array().expect("entries");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["value"], MINTED_KEY);
    assert_eq!(entries[0]["label"], "OpenRouter OAuth");
    assert_eq!(entries[0]["active"], true);

    let (status, replayed) = post_with_headers(
        app.clone(),
        "/api/keys/openrouter/oauth/exchange",
        &[],
        json!({"code": "auth_code_123", "state": state}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(replayed["error"]["code"], "bad_request");
    assert_eq!(
        fake.calls().len(),
        1,
        "replayed state must not call upstream"
    );

    let (_, shown) = get(app, "/api/keys/openrouter").await;
    assert_eq!(shown["hint"], "*******987");
    assert!(!shown.to_string().contains(MINTED_KEY));
}

#[tokio::test]
async fn custom_label_from_start_is_saved_in_secrets_json() {
    without_env_key();
    let fixture = Fixture::new("oauth-label");
    let fake = FakeOpenRouter::start(200, json!({"key": MINTED_KEY})).await;
    let app = fixture.app_asking(&fake.base);

    let (status, started) = post_with_headers(
        app.clone(),
        "/api/keys/openrouter/oauth/start",
        &[],
        json!({
            "callback_url": "http://127.0.0.1:8000/settings?section=profiles",
            "label": "  Personal account  "
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let state = query_params(started["authorize_url"].as_str().unwrap())
        .remove("state")
        .unwrap();

    let (status, _) = post_with_headers(
        app,
        "/api/keys/openrouter/oauth/exchange",
        &[],
        json!({"code": "c1", "state": state}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let file = secrets_file(&fixture);
    assert_eq!(file["api_key_openrouter"][0]["label"], "Personal account");
}

#[tokio::test]
async fn expired_and_unknown_states_are_rejected_without_calling_upstream() {
    without_env_key();
    let fixture = Fixture::new("oauth-expired");
    let fake = FakeOpenRouter::start(200, json!({"key": MINTED_KEY})).await;
    let shared = Shared::new(fixture.data(), &fake.base).with_oauth_ttl(Duration::from_millis(25));
    let app = router(shared, Hosts::default());

    let (status, started) = post_with_headers(
        app.clone(),
        "/api/keys/openrouter/oauth/start",
        &[],
        json!({"callback_url": "http://localhost:8000/settings"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let state = query_params(started["authorize_url"].as_str().unwrap())
        .remove("state")
        .unwrap();

    tokio::time::sleep(Duration::from_millis(45)).await;

    let (status, expired) = post_with_headers(
        app.clone(),
        "/api/keys/openrouter/oauth/exchange",
        &[],
        json!({"code": "c1", "state": state}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(expired["error"]["code"], "bad_request");

    let (status, unknown) = post_with_headers(
        app.clone(),
        "/api/keys/openrouter/oauth/exchange",
        &[],
        json!({"code": "c1", "state": "not-a-real-state"}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(unknown["error"]["code"], "bad_request");

    let (status, empty) = post_with_headers(
        app,
        "/api/keys/openrouter/oauth/exchange",
        &[],
        json!({"code": "   ", "state": "abc"}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(empty["error"]["code"], "bad_request");
    assert!(fake.calls().is_empty());
    assert!(!fixture.data().secrets().exists());
}

#[tokio::test]
async fn upstream_exchange_error_scrubs_code_and_writes_no_key() {
    without_env_key();
    let fixture = Fixture::new("oauth-upstream-err");
    let fake = FakeOpenRouter::start(
        401,
        json!({"error": {"message": "rejected auth_code_secret_xyz"}}),
    )
    .await;
    let app = fixture.app_asking(&fake.base);

    let (_, started) = post_with_headers(
        app.clone(),
        "/api/keys/openrouter/oauth/start",
        &[],
        json!({"callback_url": "http://localhost:8000/settings"}),
    )
    .await;
    let state = query_params(started["authorize_url"].as_str().unwrap())
        .remove("state")
        .unwrap();

    let (status, failed) = post_with_headers(
        app,
        "/api/keys/openrouter/oauth/exchange",
        &[],
        json!({"code": "auth_code_secret_xyz", "state": state}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert_eq!(failed["error"]["code"], "upstream");
    assert!(
        !failed.to_string().contains("auth_code_secret_xyz"),
        "code must be scrubbed from upstream error: {failed}"
    );
    assert!(!fixture.data().secrets().exists());
}

#[tokio::test]
async fn callback_url_validation_respects_hosts_origin_and_blocks_open_redirects() {
    without_env_key();
    let fixture = Fixture::new("oauth-callback-validation");
    let shared = Shared::new(fixture.data(), "http://127.0.0.1:1/api/v1");
    let app = router(shared, Hosts::new(["taverne.example"]));

    let (status, proxy_ok) = post_with_headers(
        app.clone(),
        "/api/keys/openrouter/oauth/start",
        &[
            ("host", "taverne.example"),
            ("origin", "https://taverne.example"),
            ("sec-fetch-site", "same-origin"),
        ],
        json!({"callback_url": "https://taverne.example/settings?section=connection"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{proxy_ok}");

    let (status, ipv6_ok) = post_with_headers(
        app.clone(),
        "/api/keys/openrouter/oauth/start",
        &[],
        json!({"callback_url": "http://[::1]:8000/settings"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{ipv6_ok}");

    let rejected_cases = [
        ("external host", "https://evil.example/settings", &[][..]),
        (
            "userinfo spoofing",
            "https://localhost@evil.example/settings",
            &[][..],
        ),
        ("non-http scheme", "javascript:alert(1)", &[][..]),
        (
            "non-settings path",
            "http://localhost:8000/api/keys/openrouter",
            &[][..],
        ),
        ("fragment", "http://localhost:8000/settings#frag", &[][..]),
        (
            "injected oauth param",
            "http://localhost:8000/settings?code=forged",
            &[][..],
        ),
        (
            "origin mismatch",
            "http://127.0.0.1:9999/settings",
            &[
                ("host", "taverne.example"),
                ("origin", "https://taverne.example"),
                ("sec-fetch-site", "same-origin"),
            ][..],
        ),
    ];
    for (case, callback_url, headers) in rejected_cases {
        let (status, body) = post_with_headers(
            app.clone(),
            "/api/keys/openrouter/oauth/start",
            headers,
            json!({"callback_url": callback_url}),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{case}: {body}");
        assert_eq!(body["error"]["code"], "bad_request", "{case}");
    }

    let (status, cross_site) = post_with_headers(
        app,
        "/api/keys/openrouter/oauth/start",
        &[
            ("host", "taverne.example"),
            ("sec-fetch-site", "cross-site"),
        ],
        json!({"callback_url": "https://taverne.example/settings"}),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(cross_site["error"]["code"], "forbidden");
}

#[tokio::test]
async fn environment_key_override_still_saves_oauth_key_and_reports_environment_origin() {
    with_env_key();
    let fixture = Fixture::new("oauth-env-override");
    let fake = FakeOpenRouter::start(200, json!({"key": MINTED_KEY})).await;
    let app = fixture.app_asking(&fake.base);

    let (_, started) = post_with_headers(
        app.clone(),
        "/api/keys/openrouter/oauth/start",
        &[],
        json!({"callback_url": "http://localhost:8000/settings"}),
    )
    .await;
    let state = query_params(started["authorize_url"].as_str().unwrap())
        .remove("state")
        .unwrap();

    let (status, exchanged) = post_with_headers(
        app,
        "/api/keys/openrouter/oauth/exchange",
        &[],
        json!({"code": "c-env", "state": state}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{exchanged}");
    assert_eq!(exchanged["origin"], "environment");
    assert_eq!(exchanged["hint"], "*******env");
    assert_eq!(exchanged["keys"][0]["label"], "OpenRouter OAuth");
    assert_eq!(exchanged["keys"][0]["active"], true);
    assert!(!exchanged.to_string().contains(MINTED_KEY));
    assert!(!exchanged.to_string().contains(ENV_KEY));
}
