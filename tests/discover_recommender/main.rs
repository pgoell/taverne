mod jobs;
mod ranking;

use std::fs::{self, File};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use taverne::api::state::Shared;
use taverne::format::card::Card;
use taverne::store::characters::Characters;
use taverne::store::data_dir::{DataDir, Kind};
use tower::ServiceExt;

pub(crate) struct Scratch {
    root: PathBuf,
    pub(crate) data: DataDir,
}

impl Scratch {
    pub(crate) fn new(label: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "taverne-discover-{}-{label}-{id}",
            std::process::id()
        ));
        drop(fs::remove_dir_all(&root));
        fs::create_dir_all(&root).expect("scratch dir");
        let data = DataDir::open(&root).expect("data dir");
        Self { root, data }
    }

    pub(crate) fn seed_card(
        &self,
        name: &str,
        creator: &str,
        tags: &[&str],
        desc: &str,
        fav: bool,
    ) -> String {
        let mut card = Card {
            name: name.to_owned(),
            creator: creator.to_owned(),
            tags: tags.iter().map(|t| (*t).to_owned()).collect(),
            description: desc.to_owned(),
            first_mes: format!("Hello from {name}."),
            ..Card::default()
        };
        card.extensions.fav = fav;
        Characters::new(self.data.clone())
            .create(&card, None)
            .expect("create card")
            .stem
    }

    pub(crate) fn seed_chat(&self, stem: &str, messages: usize, age_days: u64) {
        let folder = self.data.file(Kind::Chats, &[stem]).expect("chat folder");
        fs::create_dir_all(&folder).expect("create chat folder");
        let path = folder.join("session.jsonl");
        let mut lines = Vec::with_capacity(messages + 1);
        lines.push(
            json!({
                "user_name": "You",
                "character_name": stem,
                "create_date": "2026-01-01 @00h 00m 00s 000ms"
            })
            .to_string(),
        );
        for index in 0..messages {
            lines.push(
                json!({
                    "name": if index % 2 == 0 { stem } else { "You" },
                    "is_user": index % 2 == 1,
                    "mes": format!("Message {index} in chat with {stem}.")
                })
                .to_string(),
            );
        }
        fs::write(&path, format!("{}\n", lines.join("\n"))).expect("write chat");
        let when = SystemTime::now() - Duration::from_secs(age_days * 86_400);
        File::options()
            .write(true)
            .open(&path)
            .expect("open chat")
            .set_modified(when)
            .expect("set chat mtime");
    }

    pub(crate) fn shared(&self, models_base: &str) -> Shared {
        Shared::new(self.data.clone(), models_base)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.root));
    }
}

pub(crate) async fn send(app: Router, request: Request<Body>) -> (StatusCode, Value) {
    let answer = app.oneshot(request).await.unwrap();
    let status = answer.status();
    let bytes = answer.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap())
}

pub(crate) fn json_req(method: &str, uri: &str, payload: &Value) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(payload.to_string()))
        .unwrap()
}

pub(crate) fn get_req(uri: &str) -> Request<Body> {
    Request::builder().uri(uri).body(Body::empty()).unwrap()
}
