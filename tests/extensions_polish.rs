use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use taverne::api::app::router;
use taverne::api::guard::Hosts;
use taverne::api::state::Shared;
use taverne::extensions::script::commands::registry;
use taverne::store::data_dir::DataDir;
use tower::ServiceExt;

struct Scratch {
    root: PathBuf,
    data: DataDir,
}

impl Scratch {
    fn new(label: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("taverne-ext-{}-{label}-{id}", std::process::id()));
        drop(fs::remove_dir_all(&root));
        fs::create_dir_all(&root).expect("scratch dir");
        let data = DataDir::open(&root).expect("data dir");
        Self { root, data }
    }

    fn app(&self) -> Router {
        router(
            Shared::new(self.data.clone(), "http://127.0.0.1:1/api/v1"),
            Hosts::default(),
        )
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.root));
    }
}

async fn send(app: Router, request: Request<Body>) -> (StatusCode, Value) {
    let answer = app.oneshot(request).await.unwrap();
    let status = answer.status();
    let bytes = answer.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap())
}

fn json_req(method: &str, uri: &str, payload: &Value) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(payload.to_string()))
        .unwrap()
}

#[test]
fn extension_stscript_commands_are_registered() {
    let reg = registry();
    for name in [
        "summarize",
        "translate",
        "caption",
        "expression-classify",
        "classify",
        "expression-list",
        "expressions",
        "expression-fallback",
    ] {
        assert!(reg.look_up(name).is_some(), "missing command /{name}");
    }
}

#[tokio::test]
async fn regex_scripts_crud_round_trip() {
    let scratch = Scratch::new("regex-crud");
    let (status, created) = send(
        scratch.app(),
        json_req(
            "POST",
            "/api/regex/scripts",
            &json!({
                "name": "Drop OOC",
                "find": "/\\(OOC:.*?\\)/gi",
                "replace": "",
                "placement": [2],
                "markdown_only": true,
            }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let scripts = created["global"].as_array().unwrap();
    assert_eq!(scripts.len(), 1);
    let id = scripts[0]["id"].as_str().unwrap().to_owned();
    assert_eq!(scripts[0]["name"], "Drop OOC");

    let (status, updated) = send(
        scratch.app(),
        json_req(
            "PATCH",
            &format!("/api/regex/scripts/{id}"),
            &json!({
                "name": "Clean OOC",
                "find": "/\\[OOC:.*?\\]/gi",
                "replace": "",
                "placement": [1, 2],
                "markdown_only": true,
            }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["global"][0]["name"], "Clean OOC");
    assert_eq!(updated["global"][0]["placement"], json!([1, 2]));

    let (status, after_delete) = send(
        scratch.app(),
        Request::builder()
            .method("DELETE")
            .uri(format!("/api/regex/scripts/{id}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(after_delete["global"].as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn speech_openai_settings_and_validation() {
    let scratch = Scratch::new("speech-openai");
    let (status, updated) = send(
        scratch.app(),
        json_req(
            "PUT",
            "/api/speech/settings",
            &json!({
                "enabled": true,
                "currentProvider": "OpenAI Compatible",
                "OpenAI Compatible": {
                    "provider_endpoint": "http://127.0.0.1:8880/v1/audio/speech",
                    "model": "kokoro",
                    "voiceMap": { "[Default Voice]": "af_bella" },
                },
            }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["currentProvider"], "OpenAI Compatible");
    let compat = updated["OpenAI Compatible"].as_object().unwrap();
    assert_eq!(compat["model"], "kokoro");
    assert_eq!(compat["voiceMap"]["[Default Voice]"], "af_bella");
    assert!(updated.get("OpenAI").is_none());
    let allowed = ["provider_endpoint", "model", "voiceMap"];
    assert!(compat.keys().all(|k| allowed.contains(&k.as_str())));

    let (empty_status, _) = send(
        scratch.app(),
        json_req("POST", "/api/speech", &json!({ "text": "   " })),
    )
    .await;
    assert_eq!(empty_status, StatusCode::BAD_REQUEST);
}
