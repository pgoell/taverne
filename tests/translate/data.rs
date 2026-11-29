use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use serde_json::Value;
use taverne::api::app::router;
use taverne::api::guard::Hosts;
use taverne::api::state::Shared;
use taverne::store::chats::Revision;
use taverne::store::data_dir::{DataDir, Kind};
use tower::ServiceExt;

/// A data folder of its own, with the whole app over it.
pub(crate) struct Folder {
    root: PathBuf,
}

impl Folder {
    pub(crate) fn new(label: &str) -> Self {
        static MADE: AtomicU64 = AtomicU64::new(0);
        let turn = MADE.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "taverne-translate-{}-{label}-{turn}",
            std::process::id()
        ));
        drop(fs::remove_dir_all(&root));
        fs::create_dir_all(&root).expect("a scratch data folder");
        Self { root }
    }

    pub(crate) fn data(&self) -> DataDir {
        DataDir::open(&self.root).expect("the data folder opens")
    }

    pub(crate) fn app(&self) -> Router {
        router(
            Shared::new(self.data(), "http://127.0.0.1:1/api/v1"),
            Hosts::default(),
        )
    }

    fn put(&self, path: &Path, text: &str) {
        self.data()
            .write(path, &mut text.as_bytes())
            .expect("the file is written");
    }

    /// Writes `settings.json` with `extension_settings.translate` holding
    /// `translate`, which is JSON written as the file holds it.
    pub(crate) fn settings(&self, translate: &str) {
        let data = self.data();
        self.put(
            &data.settings(),
            &format!(r#"{{"extension_settings":{{"translate":{translate}}}}}"#),
        );
    }

    /// Writes `secrets.json` as SillyTavern's older releases wrote it, a
    /// plain string per name.
    pub(crate) fn secrets(&self, secrets: &str) {
        let data = self.data();
        self.put(&data.secrets(), secrets);
    }

    /// Writes a chat of `card` and answers the revision it now holds.
    pub(crate) fn chat(&self, card: &str, chat: &str, text: &str) -> String {
        let data = self.data();
        let path = data
            .file(Kind::Chats, &[card, &format!("{chat}.jsonl")])
            .expect("a chat path");
        self.put(&path, text);
        Revision::of(text.as_bytes()).to_string()
    }

    /// The chat as it stands on disk.
    pub(crate) fn read_chat(&self, card: &str, chat: &str) -> String {
        let path = self
            .data()
            .file(Kind::Chats, &[card, &format!("{chat}.jsonl")])
            .expect("a chat path");
        fs::read_to_string(path).expect("the chat is there")
    }

    /// One message of the chat, as JSON.
    pub(crate) fn message(&self, card: &str, chat: &str, index: usize) -> Value {
        let text = self.read_chat(card, chat);
        let line = text.lines().nth(index + 1).expect("the message is there");
        serde_json::from_str(line).expect("the message is JSON")
    }

    /// What `secrets.json` holds now.
    pub(crate) fn read_secrets(&self) -> Value {
        let text = fs::read_to_string(self.data().secrets()).expect("secrets.json is there");
        serde_json::from_str(&text).expect("secrets.json is JSON")
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.root));
    }
}

/// Sends `request` to the app and reads the whole answer.
pub(crate) async fn ask(app: Router, request: Request<Body>) -> (StatusCode, Value) {
    let answer = app.oneshot(request).await.expect("an answer");
    let status = answer.status();
    let body = answer
        .into_body()
        .collect()
        .await
        .expect("a body")
        .to_bytes();
    let value = if body.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&body).expect("the answer is JSON")
    };
    (status, value)
}

/// A request that reads.
pub(crate) fn get(path: &str) -> Request<Body> {
    Request::builder()
        .uri(path)
        .body(Body::empty())
        .expect("a request")
}

/// A request that writes, as the same-origin guard asks for one: with a media
/// type a page cannot send another site unasked.
pub(crate) fn sending(method: &str, path: &str, body: Value) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(path)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .expect("a request")
}

/// A request with no body that writes.
pub(crate) fn calling(method: &str, path: &str) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(path)
        .body(Body::empty())
        .expect("a request")
}
