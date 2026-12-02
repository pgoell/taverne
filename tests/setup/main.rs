use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use axum::Router;
use axum::body::{Body, Bytes};
use axum::http::{HeaderMap, Request, StatusCode, header};
use http_body_util::BodyExt;
use image::{ImageFormat, Rgb, RgbImage};
use serde_json::Value;
use taverne::api::app::router;
use taverne::api::guard::Hosts;
use taverne::api::state::Shared;
use taverne::format::card::Card;
use taverne::provider::chat::connect::Api;
use taverne::store::characters::Characters;
use taverne::store::characters::sites::Sites;
use taverne::store::data_dir::{DataDir, Kind};
use tower::ServiceExt;

mod characters;
mod chats;
mod presets;
mod provider;
mod settings;
mod worlds;

/// The `settings.json` the store tests read: the personas taverne knows, the
/// global lorebook selection, and the selected chat completion preset, among
/// hundreds of keys taverne knows nothing about.
const SETTINGS: &str = include_str!("../store/settings/settings.json");

/// SillyTavern 1.19.0's shipped chat completion preset, the fixture the preset
/// round-trip test reads, with its twelve prompts and its order.
const SHIPPED_PRESET: &str = include_str!("../presets/openai/Default.json");

/// That preset as SillyTavern's own save writes it. The file in the repository
/// ends in a newline that `JSON.stringify(preset, null, 4)` does not write.
pub fn preset() -> &'static str {
    SHIPPED_PRESET
        .strip_suffix('\n')
        .expect("a shipped preset ends in a newline")
}

/// A lorebook as SillyTavern writes one: the entries keyed by their `uid`, and
/// the bytes `JSON.stringify(data, null, 4)` gives.
pub const LOREBOOK: &str = r#"{
    "entries": {
        "0": {
            "uid": 0,
            "key": [
                "engine"
            ],
            "keysecondary": [],
            "comment": "The engine",
            "content": "The engine fills a hall.",
            "constant": false,
            "selective": true,
            "order": 100,
            "position": 0,
            "disable": false
        }
    }
}"#;

/// The chat the card is created with: a header, then one message whose text
/// holds a lone surrogate escape, which is no character and which only the
/// chat writer puts back as SillyTavern wrote it.
const CHAT: &str = concat!(
    r#"{"user_name":"User","character_name":"Ada","chat_metadata":{"integrity":"abc"}}"#,
    "\n",
    r#"{"name":"Ada","is_user":false,"mes":"half a face: \ud83d"}"#,
);

/// The card the chat belongs to.
pub const CARD: &str = "Ada";

/// The chat of that card, without `.jsonl`.
pub const CHAT_NAME: &str = "Ada - 2026";

/// A data folder of its own for one test, holding what SillyTavern would have
/// put there: the settings, a lorebook, a chat completion preset, a card and a
/// chat for it. The folder goes when the test ends.
pub struct Fixture {
    root: PathBuf,
}

impl Fixture {
    pub fn new(label: &str) -> Self {
        static MADE: AtomicU64 = AtomicU64::new(0);
        let turn = MADE.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("taverne-{}-{label}-{turn}", std::process::id()));
        drop(fs::remove_dir_all(&root));
        fs::create_dir_all(root.join("data")).expect("a scratch data folder");
        let made = Self { root };
        made.fill();
        made
    }

    fn fill(&self) {
        let data = self.data();
        self.put(&data.settings(), SETTINGS);
        self.put(&named(&data, Kind::Worlds, "Lorebook.json"), LOREBOOK);
        self.put(
            &named(&data, Kind::OpenAiSettings, "Default.json"),
            preset(),
        );
        let card = Card {
            name: CARD.to_owned(),
            ..Card::default()
        };
        let made = Characters::new(data.clone())
            .create(&card, None)
            .expect("the card is written");
        assert_eq!(made.stem, CARD, "the fixture card took another file name");
        let chat = data
            .file(Kind::Chats, &[CARD, &format!("{CHAT_NAME}.jsonl")])
            .expect("a chat path");
        self.put(&chat, CHAT);
    }

    fn put(&self, path: &Path, text: &str) {
        self.data()
            .write(path, &mut text.as_bytes())
            .unwrap_or_else(|error| panic!("{} is written: {error}", path.display()));
    }

    pub fn data(&self) -> DataDir {
        DataDir::open(&self.root.join("data")).expect("the data folder opens")
    }

    /// The whole app over this folder, with a model list nothing answers at.
    pub fn app(&self) -> Router {
        self.app_asking("http://127.0.0.1:1/api/v1")
    }

    /// The whole app over this folder, asking `models` for the model list.
    pub fn app_asking(&self, models: &str) -> Router {
        router(Shared::new(self.data(), models), Hosts::default())
    }

    /// The whole app over this folder, sending requests for `api` to `base`.
    pub fn app_sending(&self, api: Api, base: &str) -> Router {
        router(
            Shared::new(self.data(), "http://127.0.0.1:1/api/v1").with_base(api, base),
            Hosts::default(),
        )
    }

    /// The whole app over this folder, fetching cards from `sites`.
    pub fn app_fetching(&self, sites: Sites) -> Router {
        router(
            Shared::new(self.data(), "http://127.0.0.1:1/api/v1").with_sites(sites),
            Hosts::default(),
        )
    }

    /// The text of a file under the user folder, as it now stands.
    pub fn text(&self, path: &Path) -> String {
        fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    }

    /// The `settings.json` as it now stands.
    pub fn settings(&self) -> Value {
        serde_json::from_str(&self.text(&self.data().settings())).expect("the settings are JSON")
    }

    /// The chat file of the fixture's card.
    pub fn chat(&self) -> PathBuf {
        self.data()
            .file(Kind::Chats, &[CARD, &format!("{CHAT_NAME}.jsonl")])
            .expect("a chat path")
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.root));
    }
}

pub fn named(data: &DataDir, kind: Kind, name: &str) -> PathBuf {
    data.file(kind, &[name]).expect("a file name")
}

/// Writes `body` as the `kind` file `name.json`, which is a preset or a
/// template of that folder.
pub fn write_json(data: &DataDir, kind: Kind, name: &str, body: &Value) {
    let path = named(data, kind, &format!("{name}.json"));
    fs::create_dir_all(path.parent().expect("a folder")).expect("the folder is made");
    fs::write(path, body.to_string()).expect("the file is written");
}

/// Sends one request to `app` in process and reads the whole answer. An empty
/// body comes back as `Value::Null`, which is what a 204 answers with.
pub async fn ask(
    app: Router,
    method: &str,
    path: &str,
    sent: Option<Value>,
) -> (StatusCode, Value) {
    let mut request = Request::builder().method(method).uri(path);
    let body = match sent {
        Some(value) => {
            request = request.header(header::CONTENT_TYPE, "application/json");
            Body::from(value.to_string())
        }
        None => Body::empty(),
    };
    let answer = app
        .oneshot(request.body(body).expect("a request"))
        .await
        .expect("an answer");
    let status = answer.status();
    let bytes = answer
        .into_body()
        .collect()
        .await
        .expect("the whole body")
        .to_bytes();
    let read = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).expect("a JSON body")
    };
    (status, read)
}

pub async fn get(app: Router, path: &str) -> (StatusCode, Value) {
    ask(app, "GET", path, None).await
}

pub async fn put(app: Router, path: &str, sent: Value) -> (StatusCode, Value) {
    ask(app, "PUT", path, Some(sent)).await
}

pub async fn delete(app: Router, path: &str) -> (StatusCode, Value) {
    ask(app, "DELETE", path, None).await
}

/// Sends `body` as `kind`, and reads the answer as bytes, headers and all.
pub async fn send(
    app: Router,
    method: &str,
    path: &str,
    kind: &str,
    body: Vec<u8>,
) -> (StatusCode, HeaderMap, Bytes) {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header(header::CONTENT_TYPE, kind)
        .body(Body::from(body))
        .expect("a request");
    let answer = app.oneshot(request).await.expect("an answer");
    let status = answer.status();
    let headers = answer.headers().clone();
    let bytes = answer
        .into_body()
        .collect()
        .await
        .expect("the whole body")
        .to_bytes();
    (status, headers, bytes)
}

pub async fn fetch(app: Router, path: &str) -> (StatusCode, HeaderMap, Bytes) {
    send(app, "GET", path, "application/octet-stream", Vec::new()).await
}

/// A plain PNG of `width` by `height` in one colour, with no card in it.
pub fn picture(width: u32, height: u32, colour: [u8; 3]) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    RgbImage::from_pixel(width, height, Rgb(colour))
        .write_to(&mut out, ImageFormat::Png)
        .expect("a PNG");
    out.into_inner()
}

/// The width and height of a picture.
pub fn size(bytes: &[u8]) -> (u32, u32) {
    let read = image::load_from_memory(bytes).expect("a picture");
    (read.width(), read.height())
}
