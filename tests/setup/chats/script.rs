use axum::http::StatusCode;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use taverne::format::chat::Chat;
use taverne::store::data_dir::Kind;
use taverne::store::settings::file::{Settings, SettingsError};
use tower::ServiceExt;

use super::reply::events;
use super::reply::posted;
use super::{BEA, bea, route, start};
use crate::Fixture;

/// A chat with Bea to run scripts in.
struct Scene {
    fixture: Fixture,
    chat: String,
}

impl Scene {
    async fn new(label: &str) -> Self {
        let fixture = Fixture::new(label);
        bea(&fixture);
        let (chat, _revision) = start(&fixture, BEA, json!({})).await;
        Self { fixture, chat }
    }

    /// Runs `script` and reads its stream to the end.
    async fn run(&self, script: &str) -> Vec<(String, Value)> {
        let path = route(BEA, &self.chat, "/script");
        let answer = self
            .fixture
            .app()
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
    fn file(&self) -> Chat {
        let path = self
            .fixture
            .data()
            .file(Kind::Chats, &[BEA, &format!("{}.jsonl", self.chat)])
            .expect("a chat path");
        Chat::parse(&self.fixture.text(&path))
    }
}

/// The last event of a run, which ends it.
fn ended(events: &[(String, Value)]) -> &Value {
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
