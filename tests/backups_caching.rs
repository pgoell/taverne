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
use taverne::format::chat::Timestamp;
use taverne::store::chats::{Chats, Revision};
use taverne::store::data_dir::{DataDir, Kind};
use tower::ServiceExt;

const SAMPLE_CHAT: &str = concat!(
    r#"{"user_name":"User","character_name":"Mira","create_date":"2026-01-05@09h03m07s042ms","chat_metadata":{}}"#,
    "\n",
    r#"{"name":"Mira","is_user":false,"is_system":false,"send_date":"2026-01-05T09:03:07.042Z","mes":"Hello!","extra":{}}"#,
);

struct Scratch {
    root: PathBuf,
    data: DataDir,
}

impl Scratch {
    fn new(label: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("taverne-bc-{}-{label}-{id}", std::process::id()));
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
    let body = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap()
    };
    (status, body)
}

fn json_req(method: &str, uri: &str, payload: &Value) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(payload.to_string()))
        .unwrap()
}

#[tokio::test]
async fn backups_list_and_restore_isolated_per_card() {
    let scratch = Scratch::new("backups");
    let folder = scratch.data.file(Kind::Chats, &["Mira"]).unwrap();
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("Evening.jsonl"), SAMPLE_CHAT).unwrap();

    let chats = Chats::new(scratch.data.clone());
    let seen = Revision::of(SAMPLE_CHAT.as_bytes());
    let t1 = Timestamp::from_unix_millis(1_767_603_787_000);
    let ((), _) = chats
        .change("Mira", "Evening", &seen, t1, |chat| {
            assert!(chat.edit(0, "Edited hello!"));
            Ok(())
        })
        .unwrap();

    let bell_folder = scratch.data.file(Kind::Chats, &["Mira Bell"]).unwrap();
    fs::create_dir_all(&bell_folder).unwrap();
    fs::write(bell_folder.join("Morning.jsonl"), SAMPLE_CHAT).unwrap();
    let ((), _) = chats
        .change("Mira Bell", "Morning", &seen, t1, |chat| {
            assert!(chat.edit(0, "Bell edit!"));
            Ok(())
        })
        .unwrap();

    let (status, listed) = send(
        scratch.app(),
        Request::builder()
            .uri("/api/characters/Mira/backups")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let entries = listed.as_array().unwrap();
    assert_eq!(entries.len(), 1);
    let backup_name = entries[0]["name"].as_str().unwrap().to_owned();
    assert!(backup_name.starts_with("chat_mira_"));
    assert!(!backup_name.starts_with("chat_mira_bell_"));
    assert!(entries[0]["stamp"].as_str().is_some());

    let (bell_status, bell_listed) = send(
        scratch.app(),
        Request::builder()
            .uri("/api/characters/Mira%20Bell/backups")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(bell_status, StatusCode::OK);
    let bell_backup = bell_listed.as_array().unwrap()[0]["name"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(bell_backup.starts_with("chat_mira_bell_"));

    let (prefix_status, _) = send(
        scratch.app(),
        json_req(
            "POST",
            &format!("/api/characters/Mira/backups/{bell_backup}/restore"),
            &json!({}),
        ),
    )
    .await;
    assert_eq!(prefix_status, StatusCode::NOT_FOUND);

    let (other_status, _) = send(
        scratch.app(),
        json_req(
            "POST",
            &format!("/api/characters/Other/backups/{backup_name}/restore"),
            &json!({}),
        ),
    )
    .await;
    assert_eq!(other_status, StatusCode::NOT_FOUND);

    let (restore_status, restored) = send(
        scratch.app(),
        json_req(
            "POST",
            &format!("/api/characters/Mira/backups/{backup_name}/restore"),
            &json!({ "name": "Evening Restored" }),
        ),
    )
    .await;
    assert_eq!(restore_status, StatusCode::CREATED);
    assert_eq!(restored["name"], "Evening Restored");

    let restored_chat = chats.read("Mira", "Evening Restored").unwrap();
    assert_eq!(restored_chat.message(0).unwrap().text(), "Edited hello!");
    assert!(chats.read("Mira", "Evening").is_ok());
}

#[tokio::test]
async fn caching_settings_round_trip_with_defaults() {
    let scratch = Scratch::new("caching");
    let (status, initial) = send(
        scratch.app(),
        Request::builder()
            .uri("/api/caching/settings")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        initial,
        json!({
            "cachingAtDepth": 2,
            "enableSystemPromptCache": true,
            "extendedTTL": false,
            "stabilizePrefix": true,
        })
    );

    let (status, updated) = send(
        scratch.app(),
        json_req(
            "PUT",
            "/api/caching/settings",
            &json!({ "cachingAtDepth": -1, "extendedTTL": true, "stabilizePrefix": false }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        updated,
        json!({
            "cachingAtDepth": -1,
            "enableSystemPromptCache": true,
            "extendedTTL": true,
            "stabilizePrefix": false,
        })
    );
}
