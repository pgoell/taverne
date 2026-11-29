use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use axum::Router;
use axum::body::{Body, BodyDataStream};
use axum::http::{Request, StatusCode, header};
use futures_util::StreamExt;
use serde_json::{Value, json};
use taverne::api::app::router;
use taverne::api::guard::Hosts;
use taverne::api::state::Shared;
use taverne::store::chats::Revision;
use taverne::store::data_dir::{DataDir, Kind};
use tower::ServiceExt;

const WAIT: Duration = Duration::from_secs(10);

struct Folder {
    root: PathBuf,
}

impl Folder {
    fn new(label: &str) -> Self {
        static MADE: AtomicU64 = AtomicU64::new(0);
        let turn = MADE.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "taverne-events-{}-{label}-{turn}",
            std::process::id()
        ));
        drop(fs::remove_dir_all(&root));
        fs::create_dir_all(&root).expect("a scratch data folder");
        Self { root }
    }

    fn data(&self) -> DataDir {
        DataDir::open(&self.root).expect("the data folder opens")
    }

    fn app(&self) -> Router {
        router(
            Shared::new(self.data(), "http://127.0.0.1:1/api/v1"),
            Hosts::default(),
        )
    }

    fn write(&self, kind: Kind, names: &[&str], text: &str) -> PathBuf {
        let path = self.data().file(kind, names).expect("a path");
        self.data()
            .write(&path, &mut text.as_bytes())
            .expect("the file is written");
        path
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.root));
    }
}

/// The events of `GET /api/events`, each its `id` and its data.
struct Events {
    body: BodyDataStream,
    held: String,
}

impl Events {
    async fn open(app: Router, last: Option<&str>) -> Self {
        let mut request = Request::get("/api/events");
        if let Some(last) = last {
            request = request.header("last-event-id", last);
        }
        let answer = app
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .expect("an answer");
        assert_eq!(answer.status(), StatusCode::OK);
        assert_eq!(
            answer.headers()[header::CONTENT_TYPE],
            "text/event-stream",
            "the feed is server-sent events"
        );
        Self {
            body: answer.into_body().into_data_stream(),
            held: String::new(),
        }
    }

    async fn next(&mut self) -> (Option<String>, Value) {
        tokio::time::timeout(WAIT, self.read())
            .await
            .expect("an event in time")
    }

    async fn read(&mut self) -> (Option<String>, Value) {
        loop {
            if let Some(end) = self.held.find("\n\n") {
                let block: String = self.held.drain(..end + 2).collect();
                let mut id = None;
                let mut data = None;
                for line in block.lines() {
                    if let Some(found) = line.strip_prefix("id: ") {
                        id = Some(found.to_owned());
                    } else if let Some(found) = line.strip_prefix("data: ") {
                        data = Some(serde_json::from_str(found).expect("JSON data"));
                    }
                }
                if let Some(data) = data {
                    return (id, data);
                }
                continue;
            }
            let chunk = self.body.next().await.expect("the feed goes on");
            self.held
                .push_str(std::str::from_utf8(&chunk.expect("a chunk")).expect("UTF-8"));
        }
    }

    /// The next event whose `kind` is `kind`, passing over others.
    async fn next_of(&mut self, kind: &str) -> (Option<String>, Value) {
        loop {
            let (id, data) = self.next().await;
            if data["kind"] == kind {
                return (id, data);
            }
        }
    }
}

async fn put_world(app: Router, name: &str) {
    let request = Request::put(format!("/api/worlds/{name}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({"entries": {}}).to_string()))
        .unwrap();
    let answer = app.oneshot(request).await.expect("an answer");
    assert_eq!(answer.status(), StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn sends_a_write_through_the_api() {
    let folder = Folder::new("api");
    let app = folder.app();
    let mut events = Events::open(app.clone(), None).await;
    put_world(app, "Atlas").await;
    let (id, data) = events.next_of("world").await;
    assert_eq!(data, json!({"kind": "world", "world": "Atlas"}));
    assert!(id.is_some(), "a file change carries an id");
}

#[tokio::test]
async fn sends_a_quick_reply_set_another_program_wrote() {
    let folder = Folder::new("quick-replies");
    let mut events = Events::open(folder.app(), None).await;
    folder.write(
        Kind::QuickReplies,
        &["Default.json"],
        "{\"version\": 2, \"name\": \"Default\"}",
    );
    let (id, data) = events.next_of("quick_reply_set").await;
    assert_eq!(
        data,
        json!({"kind": "quick_reply_set", "set": "Default"}),
        "a set a writer other than taverne wrote reaches every reader"
    );
    assert!(id.is_some(), "a file change carries an id");
}

#[tokio::test]
async fn sends_a_chat_another_program_wrote_with_its_revision() {
    let folder = Folder::new("outside");
    let mut events = Events::open(folder.app(), None).await;
    let text = "{\"user_name\":\"User\",\"character_name\":\"Ada\"}\n";
    folder.write(Kind::Chats, &["Ada", "Ada - 2026.jsonl"], text);
    let (_, data) = events.next_of("chat").await;
    assert_eq!(
        data,
        json!({
            "kind": "chat",
            "card": "Ada",
            "chat": "Ada - 2026",
            "revision": Revision::of(text.as_bytes()).to_string(),
        })
    );
}

#[tokio::test]
async fn sends_a_deleted_group_chat_without_a_revision() {
    let folder = Folder::new("deleted");
    let path = folder.write(Kind::GroupChats, &["1700000000000.jsonl"], "{}\n");
    let mut events = Events::open(folder.app(), None).await;
    fs::remove_file(path).expect("the chat is deleted");
    let (_, data) = events.next_of("chat").await;
    assert_eq!(
        data,
        json!({"kind": "chat", "card": null, "chat": "1700000000000", "revision": null})
    );
}

#[tokio::test]
async fn passes_over_temp_files_and_backups() {
    let folder = Folder::new("quiet");
    let mut events = Events::open(folder.app(), None).await;
    folder.write(Kind::Backups, &["chat_Ada_20260101.jsonl"], "{}\n");
    fs::create_dir_all(folder.data().path(Kind::Worlds)).unwrap();
    fs::write(
        folder.data().path(Kind::Worlds).join(".Atlas.json.1.tmp"),
        "{}",
    )
    .unwrap();
    folder.write(Kind::Characters, &["Ada.png"], "not really a card");
    let (_, data) = events.next().await;
    assert_eq!(data, json!({"kind": "character", "card": "Ada"}));
}

#[tokio::test]
async fn sends_a_reconnecting_reader_what_it_missed() {
    let folder = Folder::new("missed");
    let app = folder.app();
    let mut events = Events::open(app.clone(), None).await;
    put_world(app.clone(), "First").await;
    let (first, _) = events.next_of("world").await;
    drop(events);
    put_world(app.clone(), "Second").await;
    let mut watching = Events::open(app.clone(), None).await;
    watching.next_of("world").await;
    let mut events = Events::open(app, first.as_deref()).await;
    let (_, data) = events.next().await;
    assert_eq!(data, json!({"kind": "world", "world": "Second"}));
}

#[tokio::test]
async fn tells_a_reader_from_before_to_read_everything_again() {
    let folder = Folder::new("resync");
    let mut events = Events::open(folder.app(), Some("1")).await;
    let (id, data) = events.next().await;
    assert_eq!(data, json!({"kind": "resync"}));
    assert_eq!(id, None, "a resync carries no id");
}
