use std::sync::{Arc, Mutex};

use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};
use serde_json::{Value, json};
use taverne::store::index::vectors::Vectors;
use tokio::net::TcpListener;

use super::posted;
use crate::chats::messages::attachments::upload;
use crate::chats::{BEA, bea, route, start};
use crate::{Fixture, ask, delete};

/// The prompt the dry run shows for the scene: the Data Bank's chunks below
/// the main prompt, the vectorized entry where world info goes before the
/// character, and the old message about the sword two messages from the end,
/// out of its own place in the history.
const GOLDEN: &str = include_str!("golden/vectors.json");

/// The words the fake embeds by: each text's embedding counts how often it
/// holds each of them, so texts about the same things come out close.
const WORDS: [&str; 8] = [
    "sword", "dragon", "castle", "river", "bread", "storm", "music", "garden",
];

pub(crate) const MODEL: &str = "fake/embed";

pub(crate) const SPACE: &str = "openrouter:fake/embed";

/// An embeddings endpoint in OpenAI's shape that keeps every text it was asked
/// to embed.
pub(crate) struct Embedder {
    pub(crate) base: String,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Embedder {
    pub(crate) async fn start() -> Self {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let app = Router::new()
            .route("/api/v1/embeddings", post(embed))
            .with_state(Arc::clone(&asked));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/api/v1", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        Self { base, asked }
    }

    /// The texts embedded since the last call.
    pub(crate) fn taken(&self) -> Vec<String> {
        std::mem::take(&mut *self.asked.lock().unwrap())
    }
}

async fn embed(
    State(asked): State<Arc<Mutex<Vec<String>>>>,
    Json(body): Json<Value>,
) -> Json<Value> {
    assert_eq!(body["model"], MODEL);
    let texts: Vec<String> = body["input"]
        .as_array()
        .unwrap()
        .iter()
        .map(|text| text.as_str().unwrap().to_owned())
        .collect();
    asked.lock().unwrap().extend(texts.iter().cloned());
    let data: Vec<Value> = texts
        .iter()
        .enumerate()
        .map(|(index, text)| {
            let lower = text.to_lowercase();
            let embedding: Vec<usize> = WORDS
                .iter()
                .map(|word| lower.matches(word).count())
                .collect();
            json!({"index": index, "embedding": embedding})
        })
        .collect();
    Json(json!({"data": data}))
}

const BANK: &str = "The sword was forged in a storm.\n\nThe garden grows bread wheat.\n\nThe castle has a dragon gate.";

/// A chat with Bea of eight messages, the last asking after the sword near
/// the dragon's castle; a lorebook with an entry about the castle that no key
/// of the chat matches; a Data Bank file of three paragraphs; and vector
/// storage switched on for all three.
struct Scene {
    fixture: Fixture,
    embedder: Embedder,
    chat: String,
    revision: String,
    /// The Data Bank file's URL.
    bank: String,
}

impl Scene {
    async fn new(label: &str) -> Self {
        let fixture = Fixture::new(label);
        bea(&fixture);
        let (chat, mut revision) = start(&fixture, BEA, json!({})).await;
        let lines = [
            (true, "I lost my sword by the river."),
            (false, "The river keeps what it takes."),
            (true, "Let us bake bread."),
            (false, "Bread needs a warm oven."),
            (true, "Sing me some music."),
            (false, "Music fills the hall."),
            (true, "Where did my sword go, near the dragon castle?"),
        ];
        for (is_user, text) in lines {
            let sent = json!({
                "revision": revision,
                "name": if is_user { "User" } else { BEA },
                "is_user": is_user,
                "text": text,
            });
            let (_, added) = ask(
                fixture.app(),
                "POST",
                &route(BEA, &chat, "/messages"),
                Some(sent),
            )
            .await;
            revision = added["revision"].as_str().unwrap().to_owned();
        }
        let world = json!({"entries": {
            "0": {"uid": 0, "key": ["unicorn"], "content": "The dragon sleeps under the castle.", "vectorized": true},
            "1": {"uid": 1, "key": ["unicorn"], "content": "Unicorns graze in the garden.", "vectorized": true},
        }});
        let data = fixture.data();
        let path = data
            .file(taverne::store::data_dir::Kind::Worlds, &["Vault.json"])
            .unwrap();
        data.write(&path, &mut world.to_string().as_bytes())
            .unwrap();
        let file = upload(&fixture, "/api/user/files?name=bank.txt", BANK.as_bytes()).await;
        let mut settings = fixture.settings();
        settings["world_info"] = json!({"globalSelect": ["Vault"]});
        settings["extension_settings"]["attachments"] = json!([file]);
        settings["extension_settings"]["taverne"] = json!({
            "caching": {"stabilizePrefix": false}
        });
        settings["extension_settings"]["vectors"] = json!({
            "source": "openrouter",
            "openrouter_model": MODEL,
            "query": 1,
            "enabled_chats": true,
            "position": 1,
            "depth": 2,
            "protect": 2,
            "insert": 3,
            "enabled_files": true,
            "size_threshold_db": 0,
            "chunk_size_db": 40,
            "enabled_world_info": true,
            "max_entries": 1,
        });
        data.write(&data.settings(), &mut settings.to_string().as_bytes())
            .unwrap();
        let embedder = Embedder::start().await;
        Self {
            fixture,
            embedder,
            chat,
            revision,
            bank: file["url"].as_str().unwrap().to_owned(),
        }
    }

    fn app(&self) -> Router {
        self.fixture.app_asking(&self.embedder.base)
    }

    async fn set_key(&self) {
        let (status, _) = ask(
            self.app(),
            "PUT",
            "/api/keys/openrouter",
            Some(json!({"key": "sk-or-v1-test"})),
        )
        .await;
        assert!(status.is_success());
    }

    /// The dry run's messages, each its role, content and source.
    async fn prompt(&self) -> Value {
        use http_body_util::BodyExt;
        use tower::ServiceExt;
        let sent = json!({"revision": self.revision, "model": "openai/gpt-4o-mini"});
        let answer = self
            .app()
            .oneshot(posted(&route(BEA, &self.chat, "/reply/prompt"), &sent))
            .await
            .unwrap();
        let bytes = answer.into_body().collect().await.unwrap().to_bytes();
        let body: Value = serde_json::from_slice(&bytes).unwrap();
        let messages = body["messages"]
            .as_array()
            .unwrap_or_else(|| panic!("{body}"));
        Value::Array(
            messages
                .iter()
                .map(|message| {
                    json!({
                        "role": message["role"],
                        "content": message["content"],
                        "source": message["source"],
                    })
                })
                .collect(),
        )
    }

    fn hashes(&self, collection: &str) -> usize {
        Vectors::new(&self.fixture.data())
            .hashes(SPACE, collection)
            .unwrap()
            .len()
    }

    fn chat_collection(&self) -> String {
        format!("chat:{BEA}/{}", self.chat)
    }

    fn bank_collection(&self) -> String {
        format!("file:{}", self.bank)
    }
}

#[tokio::test]
async fn the_prompt_holds_the_recalled_message_the_files_chunks_and_the_vectorized_entry() {
    let scene = Scene::new("vectors-golden").await;
    scene.set_key().await;

    let prompt = scene.prompt().await;

    let golden: Value = serde_json::from_str(GOLDEN).unwrap();
    assert_eq!(
        prompt,
        golden,
        "{}",
        serde_json::to_string_pretty(&prompt).unwrap()
    );
}

#[tokio::test]
async fn embeds_each_text_once_and_drops_a_deleted_message() {
    let scene = Scene::new("vectors-sync").await;
    scene.set_key().await;

    let _ = scene.prompt().await;
    let first = scene.embedder.taken();
    assert!(
        first.contains(&"I lost my sword by the river.".to_owned()),
        "{first:?}"
    );
    assert!(
        first.contains(&"The castle has a dragon gate.".to_owned()),
        "{first:?}"
    );
    assert_eq!(scene.hashes(&scene.chat_collection()), 8);
    assert_eq!(scene.hashes(&scene.bank_collection()), 3);
    assert_eq!(scene.hashes("world:Vault"), 2);

    let _ = scene.prompt().await;
    assert_eq!(
        scene.embedder.taken(),
        ["Where did my sword go, near the dragon castle?"],
        "a second turn embeds only its query"
    );

    let path = route(
        BEA,
        &scene.chat,
        &format!("/messages/3?revision={}", scene.revision),
    );
    let (status, deleted) = delete(scene.app(), &path).await;
    assert!(status.is_success(), "{deleted}");
    let scene = Scene {
        revision: deleted["revision"].as_str().unwrap().to_owned(),
        ..scene
    };
    let _ = scene.prompt().await;
    assert_eq!(scene.hashes(&scene.chat_collection()), 7);
}

#[tokio::test]
async fn deleting_a_file_takes_its_chunks_out_of_the_store() {
    let scene = Scene::new("vectors-file").await;
    scene.set_key().await;
    let _ = scene.prompt().await;
    assert_eq!(scene.hashes(&scene.bank_collection()), 3);

    let (status, _) = delete(scene.app(), &format!("/api{}", scene.bank)).await;

    assert!(status.is_success());
    assert_eq!(scene.hashes(&scene.bank_collection()), 0);
}

#[tokio::test]
async fn a_deleted_store_is_rebuilt_on_the_next_turn() {
    let scene = Scene::new("vectors-rebuild").await;
    scene.set_key().await;
    let before = scene.prompt().await;
    std::fs::remove_file(scene.fixture.data().vectors()).unwrap();

    let after = scene.prompt().await;

    assert_eq!(after, before);
    assert_eq!(scene.hashes(&scene.chat_collection()), 8);
}

#[tokio::test]
async fn without_a_key_the_turn_goes_on_without_recall() {
    let scene = Scene::new("vectors-no-key").await;

    let prompt = scene.prompt().await;

    let text = prompt.to_string();
    assert!(!text.contains("Past events"), "{text}");
    assert!(text.contains("I lost my sword by the river."), "{text}");
    assert!(scene.embedder.taken().is_empty());
}

/// A chat with Bea, an embedder of its own and nothing in the Data Bank, for
/// the commands that put a file in and search it.
struct Banked {
    fixture: Fixture,
    embedder: Embedder,
    chat: String,
}

impl Banked {
    async fn new(label: &str) -> Self {
        let fixture = Fixture::new(label);
        bea(&fixture);
        let (chat, _revision) = start(&fixture, BEA, json!({})).await;
        let data = fixture.data();
        let mut settings = fixture.settings();
        settings["extension_settings"]["taverne"] = json!({
            "caching": {"stabilizePrefix": false}
        });
        settings["extension_settings"]["vectors"] = json!({
            "source": "openrouter",
            "openrouter_model": MODEL,
            "size_threshold_db": 0,
            "chunk_size_db": 40,
        });
        data.write(&data.settings(), &mut settings.to_string().as_bytes())
            .unwrap();
        let embedder = Embedder::start().await;
        let made = Self {
            fixture,
            embedder,
            chat,
        };
        let (status, _) = ask(
            made.app(),
            "PUT",
            "/api/keys/openrouter",
            Some(json!({"key": "sk-or-v1-test"})),
        )
        .await;
        assert!(status.is_success());
        made
    }

    fn app(&self) -> Router {
        self.fixture.app_asking(&self.embedder.base)
    }

    /// Runs `script` in the chat and answers what its last command left in
    /// the pipe.
    async fn run(&self, script: &str) -> String {
        use http_body_util::BodyExt;
        use tower::ServiceExt;
        let answer = self
            .app()
            .oneshot(posted(
                &route(BEA, &self.chat, "/script"),
                &json!({"script": script}),
            ))
            .await
            .unwrap();
        let bytes = answer.into_body().collect().await.unwrap().to_bytes();
        let events = crate::chats::reply::fake::events(std::str::from_utf8(&bytes).unwrap());
        let (kind, last) = events.last().expect("an event").clone();
        assert_eq!(kind, "done", "{script} stopped: {last}");
        last["pipe"].as_str().unwrap_or_default().to_owned()
    }
}

#[tokio::test]
async fn db_search_finds_the_file_db_add_put_in_the_data_bank() {
    let scene = Banked::new("db-search").await;

    let url = scene
        .run("/db-add source=global name=notes.txt The sword was forged in a storm.")
        .await;
    assert!(url.starts_with("/user/files/"), "{url}");
    let other = scene
        .run("/db-add source=global name=other.txt The garden grows bread wheat.")
        .await;

    let found = scene.run("/db-search sword").await;

    assert_eq!(
        serde_json::from_str::<Value>(&found).unwrap(),
        json!([url]),
        "{found}"
    );
    assert_eq!(
        scene.run("/db-search return=chunks sword").await.trim(),
        "The sword was forged in a storm."
    );
    assert_eq!(
        serde_json::from_str::<Value>(&scene.run("/db-search bread").await).unwrap(),
        json!([other])
    );
}

#[tokio::test]
async fn db_purge_drops_the_chunks_so_the_next_search_embeds_them_again() {
    let scene = Banked::new("db-purge").await;
    let url = scene
        .run("/db-add source=global name=notes.txt The sword was forged in a storm.")
        .await;
    scene.run("/db-ingest").await;
    let collection = format!("file:{url}");
    assert_eq!(
        Vectors::new(&scene.fixture.data())
            .hashes(SPACE, &collection)
            .unwrap()
            .len(),
        1
    );
    let _embedded = scene.embedder.taken();

    assert_eq!(scene.run("/db-purge").await, "");

    assert!(
        Vectors::new(&scene.fixture.data())
            .hashes(SPACE, &collection)
            .unwrap()
            .is_empty()
    );
    scene.run("/db-ingest").await;
    assert_eq!(scene.embedder.taken(), ["The sword was forged in a storm."]);
}
