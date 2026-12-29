use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::Value;
use taverne::api::app::router;
use taverne::api::guard::Hosts;
use taverne::api::state::Shared;
use taverne::store::chats::{Chats, Revision};
use taverne::store::data_dir::{DataDir, Kind};
use tower::ServiceExt;

const CHAT_A: &str = concat!(
    r#"{"user_name":"User","character_name":"Mira","create_date":"2026-01-05@09h03m07s042ms","chat_metadata":{}}"#,
    "\n",
    r#"{"name":"Mira","is_user":false,"is_system":false,"send_date":"2026-01-05T09:03:07.042Z","mes":"Lantern in the harbor.","extra":{}}"#,
    "\n",
    r#"{"name":"User","is_user":true,"is_system":false,"send_date":"2026-01-05T09:04:00.000Z","mes":"Walk down the pier.","extra":{}}"#,
    "\n",
    r#"{"name":"Mira","is_user":false,"is_system":false,"send_date":"2026-01-05T09:05:00.000Z","mes":"Fog rolls in.","extra":{}}"#,
);

const CHAT_B: &str = concat!(
    r#"{"user_name":"User","character_name":"Mira","create_date":"2026-01-06@09h03m07s042ms","chat_metadata":{}}"#,
    "\n",
    r#"{"name":"Mira","is_user":false,"is_system":false,"send_date":"2026-01-06T09:03:07.042Z","mes":"Another lantern glows.","extra":{}}"#,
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
            std::env::temp_dir().join(format!("taverne-ux-{}-{label}-{id}", std::process::id()));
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

#[tokio::test]
async fn delete_with_from_rewinds_chat_from_index() {
    let scratch = Scratch::new("rewind");
    let folder = scratch.data.file(Kind::Chats, &["Mira"]).unwrap();
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("Dock.jsonl"), CHAT_A).unwrap();

    let revision = Revision::of(CHAT_A.as_bytes()).to_string();
    let (status, _) = send(
        scratch.app(),
        Request::builder()
            .method("DELETE")
            .uri(format!(
                "/api/characters/Mira/chats/Dock/messages/1?revision={revision}&from=true"
            ))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let chat = Chats::new(scratch.data.clone())
        .read("Mira", "Dock")
        .unwrap();
    assert_eq!(chat.len(), 1);
    assert_eq!(chat.message(0).unwrap().text(), "Lantern in the harbor.");
}

#[tokio::test]
async fn search_can_be_scoped_to_a_single_chat() {
    let scratch = Scratch::new("scoped-search");
    let folder = scratch.data.file(Kind::Chats, &["Mira"]).unwrap();
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("Dock.jsonl"), CHAT_A).unwrap();
    fs::write(folder.join("Tower.jsonl"), CHAT_B).unwrap();

    let other_folder = scratch.data.file(Kind::Chats, &["Other"]).unwrap();
    fs::create_dir_all(&other_folder).unwrap();
    fs::write(other_folder.join("Alley.jsonl"), CHAT_B).unwrap();

    let (status, all) = send(
        scratch.app(),
        Request::builder()
            .uri("/api/chats/search?q=lantern")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(all.as_array().unwrap().len(), 3);

    let (status, by_card) = send(
        scratch.app(),
        Request::builder()
            .uri("/api/chats/search?q=lantern&card=Mira")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(by_card.as_array().unwrap().len(), 2);

    let (status, scoped) = send(
        scratch.app(),
        Request::builder()
            .uri("/api/chats/search?q=lantern&card=Mira&chat=Dock")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let hits = scoped.as_array().unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0]["chat"], "Dock");
    assert_eq!(hits[0]["message"], 0);

    let (bad_status, _) = send(
        scratch.app(),
        Request::builder()
            .uri("/api/chats/search?q=lantern&chat=Dock")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(bad_status, StatusCode::BAD_REQUEST);
}
