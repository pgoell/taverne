mod client;
mod generate;
mod quick_replies;

use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::StatusCode;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use taverne::format::chat::Chat;
use taverne::store::data_dir::Kind;
use taverne::store::settings::file::{Settings, SettingsError};
use tower::ServiceExt;

use super::reply::events;
use super::reply::fake::{Answer, Fake};
use super::reply::posted;
use super::{BEA, bea, route, start};
use crate::{Fixture, ask};

/// How many looks a test takes at a chat it expects a left run to free, and
/// how long it waits between two of them.
const TRIES: usize = 250;
const SLICE: Duration = Duration::from_millis(20);

/// A chat with Bea to run scripts in.
///
/// The app is built once and cloned per request, so every request works on the
/// one state the run under way is held in: the answer to an effect has to
/// reach the run that asked for it.
pub(crate) struct Scene {
    fixture: Fixture,
    app: Router,
    chat: String,
    /// The model's stand-in, for a scene whose scripts generate.
    pub(crate) fake: Option<Fake>,
}

impl Scene {
    async fn new(label: &str) -> Self {
        Self::built(label, None).await
    }

    /// A scene whose model answers with `answers`, in order, with a key set
    /// and a model chosen so a generation command reaches it.
    pub(crate) async fn asking(label: &str, answers: Vec<Answer>) -> Self {
        Self::built(label, Some(answers)).await
    }

    async fn built(label: &str, answers: Option<Vec<Answer>>) -> Self {
        let fixture = Fixture::new(label);
        bea(&fixture);
        let (chat, _revision) = start(&fixture, BEA, json!({})).await;
        let Some(answers) = answers else {
            let app = fixture.app();
            return Self {
                fixture,
                app,
                chat,
                fake: None,
            };
        };
        let fake = Fake::start(answers).await;
        let app = fixture.app_asking(&fake.base);
        let (status, body) = ask(
            app.clone(),
            "PUT",
            "/api/keys/openrouter",
            Some(json!({"key": "sk-or-v1-test"})),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let scene = Self {
            fixture,
            app,
            chat,
            fake: Some(fake),
        };
        scene.choose_model();
        scene
    }

    /// Names the model in the settings, where a connection profile names one,
    /// since no generation command carries a model of its own.
    fn choose_model(&self) {
        let path = self.fixture.data().settings();
        let mut settings: Value = serde_json::from_str(&self.fixture.text(&path)).expect("JSON");
        settings["oai_settings"]["chat_completion_source"] = json!("openrouter");
        settings["oai_settings"]["openrouter_model"] = json!("openai/gpt-4o-mini");
        std::fs::write(&path, settings.to_string()).expect("the settings are written");
    }

    /// Starts `script` and answers the stream of what it does, which a
    /// suspended run leaves open.
    pub(crate) async fn start(&self, script: &str) -> Streamed {
        let path = route(BEA, &self.chat, "/script");
        let answer = self
            .app
            .clone()
            .oneshot(posted(&path, &json!({"script": script})))
            .await
            .expect("an answer");
        assert_eq!(answer.status(), StatusCode::OK);
        Streamed {
            body: answer.into_body(),
            text: String::new(),
            read: 0,
        }
    }

    /// Whether the chat lets a new script start, waiting for a run that was
    /// left to let go of it.
    pub(crate) async fn free(&self) -> bool {
        let path = route(BEA, &self.chat, "/script");
        for _ in 0..TRIES {
            let answer = self
                .app
                .clone()
                .oneshot(posted(&path, &json!({"script": "/pass ok"})))
                .await
                .expect("an answer");
            if answer.status() == StatusCode::OK {
                return true;
            }
            tokio::time::sleep(SLICE).await;
        }
        false
    }

    /// Hands the run the value the effect that carries `ticket` waits for,
    /// and answers what the route said.
    pub(crate) async fn answer(&self, ticket: u64, value: &str) -> StatusCode {
        let path = route(BEA, &self.chat, &format!("/script/answers/{ticket}"));
        self.app
            .clone()
            .oneshot(posted(&path, &json!({"value": value})))
            .await
            .expect("an answer")
            .status()
    }

    /// Runs `script` and reads its stream to the end.
    pub(crate) async fn run(&self, script: &str) -> Vec<(String, Value)> {
        let path = route(BEA, &self.chat, "/script");
        let answer = self
            .app
            .clone()
            .oneshot(posted(&path, &json!({"script": script})))
            .await
            .expect("an answer");
        assert_eq!(answer.status(), StatusCode::OK);
        let bytes = answer
            .into_body()
            .collect()
            .await
            .expect("a body")
            .to_bytes();
        events(std::str::from_utf8(&bytes).expect("utf-8"))
    }

    /// The chat file as it now stands.
    pub(crate) fn file(&self) -> Chat {
        let path = self
            .fixture
            .data()
            .file(Kind::Chats, &[BEA, &format!("{}.jsonl", self.chat)])
            .expect("a chat path");
        Chat::parse(&self.fixture.text(&path))
    }

    /// The texts of the chat's messages, in order.
    pub(crate) fn texts(&self) -> Vec<String> {
        self.file()
            .messages()
            .map(|message| message.text().to_owned())
            .collect()
    }

    /// The chat's messages once it holds `wanted` of them, which a generation
    /// left to run reaches a moment after the run that started it ended.
    pub(crate) async fn settled(&self, wanted: usize) -> Vec<String> {
        for _ in 0..400 {
            let found = self.texts();
            if found.len() >= wanted {
                return found;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        self.texts()
    }
}

/// One run's stream, read an event at a time, so that a test can answer the
/// effect the run is suspended on while it is still open.
pub(crate) struct Streamed {
    body: Body,
    text: String,
    read: usize,
}

impl Streamed {
    /// The next event of the stream, waiting for it to arrive.
    pub(crate) async fn next(&mut self) -> (String, Value) {
        loop {
            let found = events(&self.text);
            if let Some(event) = found.get(self.read) {
                self.read += 1;
                return event.clone();
            }
            let frame = self
                .body
                .frame()
                .await
                .expect("the stream has not ended")
                .expect("a frame");
            if let Some(bytes) = frame.data_ref() {
                self.text
                    .push_str(std::str::from_utf8(bytes).expect("utf-8"));
            }
        }
    }
}

/// The last event of a run, which ends it.
pub(crate) fn ended(events: &[(String, Value)]) -> &Value {
    &events.last().expect("an event").1
}

#[tokio::test]
async fn the_run_streams_the_value_its_last_command_leaves_in_the_pipe() {
    let scene = Scene::new("script-done").await;

    let events = scene
        .run("/let x 2 | /mul {{var::x}} 3 | /if left={{pipe}} rule=eq right=6 {: /pass yes :}")
        .await;

    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(events[0].0, "done");
    assert_eq!(events[0].1["pipe"], "yes");
}

#[tokio::test]
async fn a_parse_error_ends_the_run_naming_its_line_and_column() {
    let scene = Scene::new("script-parse-error").await;

    let events = scene.run("/pass one\n| /nope two").await;

    let ended = ended(&events);
    assert_eq!(events.last().expect("an event").0, "error");
    assert_eq!(ended["line"], 2);
    assert_eq!(ended["column"], 3);
    assert!(
        ended["message"]
            .as_str()
            .expect("a message")
            .contains("unknown command \"/nope\""),
        "{ended}"
    );
}

#[tokio::test]
async fn abort_ends_the_run_with_its_message() {
    let scene = Scene::new("script-abort").await;

    let events = scene.run("/abort out of tea").await;

    let ended = ended(&events);
    assert_eq!(events.last().expect("an event").0, "error");
    assert_eq!(ended["message"], "out of tea");
    assert_eq!(ended["quiet"], true);
}

#[tokio::test]
async fn a_command_that_refuses_names_itself_and_where_it_stands() {
    let scene = Scene::new("script-refused").await;

    let events = scene.run("/pass one\n| /test green").await;

    let ended = ended(&events);
    assert_eq!(ended["command"], "test");
    assert_eq!(ended["line"], 2);
    assert_eq!(ended["column"], 3);
}

#[tokio::test]
async fn a_chat_variable_the_script_writes_lands_in_the_chat_file() {
    let scene = Scene::new("script-chat-variable").await;

    let events = scene
        .run("/pass {{setvar::mood::warm}}{{getvar::mood}}")
        .await;

    assert_eq!(ended(&events)["pipe"], "warm");
    let header = scene.file();
    let variables = header
        .header()
        .and_then(taverne::format::chat::Header::variables)
        .cloned()
        .expect("the chat keeps its variables");
    assert_eq!(variables["mood"], "warm");
}

#[tokio::test]
async fn a_shared_variable_written_while_a_script_runs_is_kept() {
    let scene = Scene::new("script-global-meanwhile").await;
    let data = scene.fixture.data();
    let meanwhile = async {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        Settings::change(&data, |settings| {
            let mut variables = settings.variables().cloned().unwrap_or_default();
            variables.insert("other".into(), json!("kept"));
            settings.set_variables(&variables);
            Ok::<(), SettingsError>(())
        })
        .expect("a change to the settings");
    };

    let (events, ()) = tokio::join!(
        scene.run("/delay 400 | /pass {{setglobalvar::theme::dark}}"),
        meanwhile
    );

    assert_eq!(ended(&events)["type"], "done");
    let global = &scene.fixture.settings()["extension_settings"]["variables"]["global"];
    assert_eq!(global["theme"], "dark");
    assert_eq!(global["other"], "kept");
}

#[tokio::test]
async fn a_shared_variable_the_script_writes_lands_in_the_settings() {
    let scene = Scene::new("script-global-variable").await;

    let events = scene
        .run("/pass {{setglobalvar::theme::dark}}{{getglobalvar::theme}}")
        .await;

    assert_eq!(ended(&events)["pipe"], "dark");
    let settings = scene.fixture.settings();
    assert_eq!(
        settings["extension_settings"]["variables"]["global"]["theme"],
        "dark"
    );
}

#[tokio::test]
async fn a_chat_the_folder_does_not_hold_is_not_found() {
    let fixture = Fixture::new("script-missing-chat");
    bea(&fixture);
    let path = route(BEA, "Nothing - 2026", "/script");

    let answer = fixture
        .app()
        .oneshot(posted(&path, &json!({"script": "/pass one"})))
        .await
        .expect("an answer");

    assert_eq!(answer.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_macros_of_an_argument_read_the_chat_the_run_belongs_to() {
    let scene = Scene::new("script-macros").await;

    let events = scene
        .run("/pass {{user}} heard {{char}} say {{lastMessage}}")
        .await;

    assert_eq!(
        ended(&events)["pipe"],
        "Ada Lovelace heard Bea say Hello, Ada Lovelace."
    );
}

#[tokio::test]
async fn setvar_lands_in_the_chats_metadata_and_a_later_run_reads_it_back() {
    let scene = Scene::new("script-setvar").await;

    let events = scene.run("/setvar key=mood warm").await;

    assert_eq!(ended(&events)["pipe"], "warm");
    let variables = scene
        .file()
        .header()
        .and_then(taverne::format::chat::Header::variables)
        .cloned()
        .expect("the chat keeps its variables");
    assert_eq!(variables["mood"], "warm");
    let read = scene.run("/pass {{getvar::mood}}").await;
    assert_eq!(
        ended(&read)["pipe"],
        "warm",
        "the next prompt's macros read the value off the saved metadata"
    );
}

#[tokio::test]
async fn setglobalvar_lands_in_the_settings_every_chat_shares() {
    let scene = Scene::new("script-setglobalvar").await;

    scene.run("/setglobalvar key=theme dark").await;

    let settings = scene.fixture.settings();
    assert_eq!(
        settings["extension_settings"]["variables"]["global"]["theme"],
        "dark"
    );
    let read = scene.run("/getglobalvar theme").await;
    assert_eq!(ended(&read)["pipe"], "dark");
}

#[tokio::test]
async fn listvar_shows_what_both_stores_hold() {
    let scene = Scene::new("script-listvar").await;

    scene
        .run("/setvar key=mood warm | /setglobalvar key=theme dark")
        .await;
    let events = scene.run("/listvar scope=local return=object").await;

    let shown = ended(&events)["pipe"].as_str().expect("a list").to_owned();
    assert!(
        shown.contains(r#"{"key":"mood","value":"warm","scope":"local"}"#),
        "{shown}"
    );
    assert!(
        shown.contains(r#"{"key":"theme","value":"dark","scope":"global"}"#),
        "the object form carries both stores whatever scope= said: {shown}"
    );
}

#[tokio::test]
async fn send_and_sys_write_the_chat_file_the_run_belongs_to() {
    let scene = Scene::new("script-send").await;
    let before = scene.file().len();

    scene.run("/send Tea, please. | /sys It rains.").await;

    let held = scene.file();
    assert_eq!(held.len(), before + 2);
    let said: Vec<(String, String)> = held
        .messages()
        .skip(before)
        .map(|message| {
            (
                (*message.speaker().name()).to_owned(),
                message.text().to_owned(),
            )
        })
        .collect();
    assert_eq!(
        said,
        [
            ("Ada Lovelace".to_owned(), "Tea, please.".to_owned()),
            ("System".to_owned(), "It rains.".to_owned()),
        ]
    );
}

#[tokio::test]
async fn a_chat_variable_a_script_writes_survives_a_message_the_same_run_sends() {
    let scene = Scene::new("script-send-and-set").await;

    scene
        .run("/setvar key=mood warm | /send Tea, please.")
        .await;

    let held = scene.file();
    assert_eq!(
        held.header()
            .and_then(taverne::format::chat::Header::variables)
            .and_then(|variables| variables["mood"].as_str()),
        Some("warm")
    );
    assert_eq!(
        held.messages().last().expect("a message").text(),
        "Tea, please."
    );
}

/// The chat variables the file `chat` of the card `card` holds.
fn variables_of(scene: &Scene, card: &str, chat: &str) -> serde_json::Map<String, Value> {
    let path = scene
        .fixture
        .data()
        .file(Kind::Chats, &[card, &format!("{chat}.jsonl")])
        .expect("a chat path");
    Chat::parse(&scene.fixture.text(&path))
        .header()
        .and_then(taverne::format::chat::Header::variables)
        .cloned()
        .expect("the chat keeps its variables")
}

#[tokio::test]
async fn a_variable_set_after_renamechat_lands_in_the_renamed_file() {
    let scene = Scene::new("script-renamechat-setvar").await;

    let events = scene.run("/renamechat Tea | /setvar key=mood warm").await;

    assert_eq!(ended(&events)["type"], "done", "{events:?}");
    assert_eq!(variables_of(&scene, BEA, "Tea")["mood"], "warm");
}

#[tokio::test]
async fn a_variable_set_after_rename_char_lands_in_the_moved_chat() {
    let scene = Scene::new("script-renamechar-setvar").await;

    let events = scene
        .run("/rename-char Bea II | /setvar key=mood warm | /send hi")
        .await;

    assert_eq!(ended(&events)["type"], "done", "{events:?}");
    assert_eq!(variables_of(&scene, "Bea II", &scene.chat)["mood"], "warm");
}
