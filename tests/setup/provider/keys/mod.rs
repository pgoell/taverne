use std::fs;

use axum::Router;
use axum::http::StatusCode;
use serde_json::{Value, json};
use taverne::api::app::router;
use taverne::api::guard::Hosts;
use taverne::api::state::Shared;
use taverne::provider::chat::openrouter::client::KEY_VAR;
use taverne::provider::key::Key;
use taverne::store::settings::secrets::SecretsCipher;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::{Fixture, delete, get, put};

mod oauth;

/// A made-up key, long enough for the hint to show its end.
const STORED: &str = "sk-or-v1-made-up-for-tests-xyz";

const NOWHERE: &str = "http://127.0.0.1:1/api/v1";

/// Another made-up key, for the environment.
const FROM_ENV: &str = "sk-or-v1-made-up-environment-env";

fn app_with_env<const N: usize>(fixture: &Fixture, models: &str, vars: [(&str, Key); N]) -> Router {
    router(
        Shared::new(fixture.data(), models).with_key_env(vars),
        Hosts::default(),
    )
}

fn keyless(fixture: &Fixture, models: &str) -> Router {
    app_with_env(fixture, models, [])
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

fn in_use(shown: &Value) -> Value {
    json!([shown["origin"], shown["hint"]])
}

fn secrets_file(fixture: &Fixture) -> Value {
    let text = fs::read_to_string(fixture.data().secrets()).expect("secrets.json is there");
    serde_json::from_str(&text).expect("secrets.json is JSON")
}

#[tokio::test]
async fn a_server_with_no_key_says_so() {
    let fixture = Fixture::new("keys-none");

    let (status, body) = get(keyless(&fixture, NOWHERE), "/api/keys/openrouter").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({"origin": null, "hint": null, "keys": []}));
}

#[tokio::test]
async fn a_key_set_from_the_frontend_is_kept_in_secrets_json_and_never_shown() {
    let fixture = Fixture::new("keys-set");

    let (status, body) = put(
        keyless(&fixture, NOWHERE),
        "/api/keys/openrouter",
        json!({"key": format!("  {STORED}\n")}),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(in_use(&body), json!(["stored", "*******xyz"]));
    let file = secrets_file(&fixture);
    let entries = file["api_key_openrouter"].as_array().expect("a list");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["value"], STORED);
    assert_eq!(entries[0]["active"], true);
    assert_eq!(entries[0]["label"], "taverne");
    let (_, shown) = get(keyless(&fixture, NOWHERE), "/api/keys/openrouter").await;
    assert_eq!(shown, body);
    assert!(!shown.to_string().contains(STORED));
}

#[tokio::test]
async fn the_model_list_is_asked_with_the_stored_key() {
    let fixture = Fixture::new("keys-models");
    let base = provider_taking(STORED).await;
    put(
        keyless(&fixture, NOWHERE),
        "/api/keys/openrouter",
        json!({"key": STORED}),
    )
    .await;

    let (status, body) = get(keyless(&fixture, &base), "/api/models").await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["models"][0]["id"], "a/model");
}

#[tokio::test]
async fn the_environment_variable_overrides_the_stored_key() {
    let fixture = Fixture::new("keys-env");
    let base = provider_taking(FROM_ENV).await;
    let app = app_with_env(&fixture, &base, [(KEY_VAR, Key::new(FROM_ENV))]);

    let (_, set) = put(app.clone(), "/api/keys/openrouter", json!({"key": STORED})).await;
    let (status, body) = get(app, "/api/models").await;

    assert_eq!(in_use(&set), json!(["environment", "*******env"]));
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn clearing_the_key_goes_back_to_the_one_before() {
    let fixture = Fixture::new("keys-clear");
    let app = || keyless(&fixture, NOWHERE);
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
    assert_eq!(in_use(&back), json!(["stored", "*******abc"]));
    assert_eq!(gone, json!({"origin": null, "hint": null, "keys": []}));
    assert_eq!(again, gone);
    assert_eq!(secrets_file(&fixture), json!({}));
}

#[tokio::test]
async fn an_empty_key_is_refused() {
    let fixture = Fixture::new("keys-empty");

    let (status, body) = put(
        keyless(&fixture, NOWHERE),
        "/api/keys/openrouter",
        json!({"key": "  "}),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "bad_request");
    assert!(!fixture.data().secrets().exists());
}

#[tokio::test]
async fn each_provider_keeps_several_keys_and_one_is_picked() {
    let fixture = Fixture::new("keys-several");
    let app = || keyless(&fixture, NOWHERE);
    put(
        app(),
        "/api/keys/claude",
        json!({"key": "sk-ant-made-up-first-111", "label": "work"}),
    )
    .await;
    let (_, two) = put(
        app(),
        "/api/keys/claude",
        json!({"key": "sk-ant-made-up-second-222"}),
    )
    .await;
    let first = two["keys"][0]["id"].as_str().unwrap().to_owned();

    assert_eq!(
        two["keys"]
            .as_array()
            .unwrap()
            .iter()
            .map(|key| json!([key["label"], key["hint"], key["active"]]))
            .collect::<Vec<_>>(),
        [
            json!(["work", "*******111", false]),
            json!(["taverne", "*******222", true])
        ]
    );
    let (status, picked) = put(
        app(),
        &format!("/api/keys/claude/{first}/active"),
        json!({}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(in_use(&picked), json!(["stored", "*******111"]));
    let (status, left) = delete(app(), &format!("/api/keys/claude/{first}")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(in_use(&left), json!(["stored", "*******222"]));
    let (status, _) = delete(app(), &format!("/api/keys/claude/{first}")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, openrouter) = get(app(), "/api/keys/openrouter").await;
    assert_eq!(
        openrouter["keys"],
        json!([]),
        "each provider has keys of its own"
    );
}

#[tokio::test]
async fn no_answer_carries_a_key_in_full() {
    let fixture = Fixture::new("keys-never");
    let app = || keyless(&fixture, NOWHERE);
    let secrets = [
        ("openrouter", STORED),
        ("claude", "sk-ant-made-up-for-tests-abc"),
        ("makersuite", "AIza-made-up-for-tests-def"),
        ("deepseek", "short"),
    ];
    let mut answers = Vec::new();
    for (provider, key) in secrets {
        answers.push(
            put(app(), &format!("/api/keys/{provider}"), json!({"key": key}))
                .await
                .1,
        );
        answers.push(get(app(), &format!("/api/keys/{provider}")).await.1);
    }
    let (status, listed) = get(app(), "/api/keys").await;
    assert_eq!(status, StatusCode::OK);
    answers.push(listed.clone());

    let text = serde_json::to_string(&answers).unwrap();
    for (_, key) in secrets {
        assert!(!text.contains(key), "{key} came back in {text}");
    }
    let deepseek = listed
        .as_array()
        .unwrap()
        .iter()
        .find(|provider| provider["provider"] == "deepseek")
        .unwrap();
    assert_eq!(deepseek["hint"], "**********");
}

#[tokio::test]
async fn an_unknown_provider_is_not_found() {
    let fixture = Fixture::new("keys-unknown");

    let (status, _) = put(
        keyless(&fixture, NOWHERE),
        "/api/keys/nowhere",
        json!({"key": "x"}),
    )
    .await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(!fixture.data().secrets().exists());
}

#[tokio::test]
async fn encrypted_keys_are_stored_as_envelope_and_work_through_the_api() {
    let fixture = Fixture::new("keys-encrypted");
    let base = provider_taking(STORED).await;
    let cipher = SecretsCipher::from_bytes([0x5a; 32]);
    let app = || {
        router(
            Shared::new(fixture.data().with_secrets_cipher(cipher.clone()), &base).with_key_env([]),
            Hosts::default(),
        )
    };

    let (status, added) = put(app(), "/api/keys/openrouter", json!({"key": STORED})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(in_use(&added), json!(["stored", "*******xyz"]));

    let on_disk = fs::read_to_string(fixture.data().secrets()).expect("secrets.json exists");
    assert!(!on_disk.contains(STORED));
    let envelope: Value = serde_json::from_str(&on_disk).expect("envelope JSON");
    assert_eq!(envelope["$taverne_encrypted"], json!(1));
    assert_eq!(envelope["alg"], json!("xchacha20poly1305"));

    let (status, listed) = get(app(), "/api/keys").await;
    assert_eq!(status, StatusCode::OK);
    let openrouter = listed
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["provider"] == "openrouter")
        .unwrap();
    assert_eq!(openrouter["hint"], "*******xyz");
    assert!(!listed.to_string().contains(STORED));

    let (status, models) = get(app(), "/api/models").await;
    assert_eq!(status, StatusCode::OK, "{models}");
    assert_eq!(models["models"][0]["id"], "a/model");

    let (status, failed) = get(keyless(&fixture, NOWHERE), "/api/keys").await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(failed["error"]["code"], "internal");
    assert!(!failed.to_string().contains(STORED));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn keys_added_at_the_same_moment_are_all_kept() {
    let fixture = Fixture::new("keys-concurrent");
    let app = fixture.app();

    let adding: Vec<_> = (0..20)
        .map(|n| {
            let sent = json!({"key": format!("sk-or-v1-made-up-{n}")});
            tokio::spawn(put(app.clone(), "/api/keys/openrouter", sent))
        })
        .collect();
    for added in adding {
        let (status, body) = added.await.expect("the request ends");
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    let file = secrets_file(&fixture);
    let entries = file["api_key_openrouter"].as_array().expect("a list");
    for n in 0..20 {
        let key = format!("sk-or-v1-made-up-{n}");
        assert!(entries.iter().any(|entry| entry["value"] == key), "{key}");
    }
    let active = entries.iter().filter(|entry| entry["active"] == true);
    assert_eq!((entries.len(), active.count()), (20, 1));
}
