mod no_watch;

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
use taverne::format::card::Card;
use taverne::format::chat::Timestamp;
use taverne::store::characters::Characters;
use taverne::store::chats::{Groups, NewGroup, Revision};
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

    fn path(&self, kind: Kind, names: &[&str]) -> PathBuf {
        self.data().file(kind, names).expect("a path")
    }

    fn write(&self, kind: Kind, names: &[&str], text: &str) -> PathBuf {
        let path = self.path(kind, names);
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

    /// Every event read until each of `wanted` has come, which is what a test
    /// over several writes at once can wait for, since the watcher does not
    /// say in which order it sees them.
    async fn every(&mut self, wanted: &[Value]) -> Vec<Value> {
        let mut seen: Vec<Value> = Vec::new();
        while !wanted.iter().all(|one| seen.contains(one)) {
            let (_, data) = self.next().await;
            seen.push(data);
        }
        seen
    }
}

/// The JSON the file at `path` holds.
fn read_json(path: PathBuf) -> Value {
    let text =
        fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    serde_json::from_str(&text).expect("the file holds JSON")
}

/// The first line of the chat the script runs in, which is its header.
fn chat_header(folder: &Folder) -> Value {
    let path = folder.path(Kind::Chats, &["Ada", "Ada - 2026.jsonl"]);
    let text =
        fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    taverne::format::chat::parse(&text)
        .first()
        .cloned()
        .expect("the chat holds its header")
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
    let mut watching = Events::open(app.clone(), None).await;
    put_world(app.clone(), "Second").await;
    while watching.next_of("world").await.1["world"] != "Second" {}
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

/// The chat the script runs in: a header and two messages.
const LINES: &str = concat!(
    r#"{"user_name":"User","character_name":"Ada","chat_metadata":{"integrity":"abc"}}"#,
    "\n",
    r#"{"name":"Ada","is_user":false,"mes":"The hall is warm."}"#,
    "\n",
    r#"{"name":"User","is_user":true,"mes":"It is."}"#,
    "\n",
);

/// The card `Ada` with the chat `Ada - 2026`, and an empty group `Crew`,
/// written before the feed opens so that only the script's own writes reach
/// it. Answers the group's id.
fn staged(folder: &Folder) -> String {
    let card = Card {
        name: "Ada".to_owned(),
        ..Card::default()
    };
    Characters::new(folder.data())
        .create(&card, None)
        .expect("the card is written");
    folder.write(Kind::Chats, &["Ada", "Ada - 2026.jsonl"], LINES);
    let new = NewGroup {
        name: Some("Crew".to_owned()),
        ..NewGroup::default()
    };
    Groups::new(folder.data())
        .create(new, Timestamp::from_unix_millis(0))
        .expect("the group is written")
        .id()
        .to_owned()
}

/// Runs `script` in that chat and answers the data of the event the stream
/// ends with, which is `done` for a run that finished.
async fn run_script(app: Router, script: &str) -> Value {
    let request = Request::post("/api/characters/Ada/chats/Ada%20-%202026/script")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({"script": script}).to_string()))
        .unwrap();
    let answer = app.oneshot(request).await.expect("an answer");
    assert_eq!(answer.status(), StatusCode::OK);
    let mut stream = answer.into_body().into_data_stream();
    let mut text = String::new();
    while let Some(chunk) = stream.next().await {
        text.push_str(std::str::from_utf8(&chunk.expect("a chunk")).expect("UTF-8"));
    }
    let last = text
        .lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .next_back()
        .unwrap_or_else(|| panic!("the run sent no event: {text}"));
    serde_json::from_str(last).expect("JSON data")
}

#[tokio::test]
async fn sends_every_store_one_script_wrote() {
    let folder = Folder::new("script");
    let group = staged(&folder);
    let app = folder.app();
    let mut events = Events::open(app.clone(), None).await;

    let ended = run_script(
        app,
        concat!(
            "/char-create name=Mara description=\"A stoker.\" |\n",
            "/char-find Mara |\n",
            "/tag-add name=Mara stoker |\n",
            "/member-add group=Crew Mara |\n",
            "/persona-create name=Pilot |\n",
            "/getchatbook name=Atlas |\n",
            "/createentry file=Atlas key=engine The engine fills a hall.",
        ),
    )
    .await;
    assert_eq!(
        ended,
        json!({"type": "done", "pipe": "0"}),
        "the run ends with the uid of the entry it wrote"
    );

    let settings = read_json(folder.data().settings());
    let tagged = settings["tag_map"]["Mara.png"]
        .as_array()
        .expect("the tag map holds the new character");
    assert_eq!(
        tagged.len(),
        1,
        "the character carries the tag it was given"
    );
    assert_eq!(
        Characters::new(folder.data())
            .read("Mara")
            .expect("the card is on disk")
            .card
            .name,
        "Mara",
    );
    assert_eq!(
        Groups::new(folder.data())
            .get(&group)
            .expect("the group is on disk")
            .members(),
        ["Mara.png"],
    );
    let metadata = &chat_header(&folder)["chat_metadata"];
    assert!(
        metadata["persona"]
            .as_str()
            .is_some_and(|avatar| avatar.ends_with("-Pilot.png")),
        "the chat holds the persona the script made: {metadata}",
    );
    assert_eq!(
        metadata["world_info"],
        json!("Atlas"),
        "and the lorebook the script bound to it",
    );
    assert_eq!(
        read_json(folder.path(Kind::Worlds, &["Atlas.json"]))["entries"]["0"]["key"],
        json!(["engine"]),
    );

    let seen = events
        .every(&[
            json!({"kind": "character", "card": "Mara"}),
            json!({"kind": "settings"}),
            json!({"kind": "group", "group": group}),
            json!({"kind": "world", "world": "Atlas"}),
        ])
        .await;
    assert!(
        seen.iter().any(|data| data["kind"] == "chat"
            && data["card"] == "Ada"
            && data["chat"] == "Ada - 2026"),
        "the chat the persona and the lorebook were written into is on the feed: {seen:?}",
    );
}
