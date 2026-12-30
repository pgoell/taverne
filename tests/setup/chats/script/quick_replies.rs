//! The quick replies a chat's own events run: the route a client reports an
//! open chat with, and the automation id of a world info entry that activates
//! while a reply is built.

use std::io;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::http::StatusCode;
use serde_json::{Value, json};
use taverne::api::app::router;
use taverne::api::guard::Hosts;
use taverne::api::state::Shared;
use taverne::format::chat::{Chat, Header};
use taverne::store::chats::Revision;
use taverne::store::data_dir::Kind;

use http_body_util::BodyExt;
use tower::ServiceExt;

use super::super::reply::fake::{Answer, Fake};
use super::super::reply::{events, posted, quick};
use super::{BEA, bea, route, start};
use crate::{Fixture, ask, named};

/// A chat with Bea, a quick reply set holding `replies`, quick replies turned
/// on and that set in the list every chat shows.
struct Scene {
    fixture: Fixture,
    app: Router,
    chat: String,
    /// The model's stand-in, kept alive for as long as the scene is.
    _fake: Option<Fake>,
    revision: String,
}

impl Scene {
    async fn new(label: &str, replies: Value) -> Self {
        Self::built(label, replies, None).await
    }

    /// The same scene with a model that answers once, so a reply can be asked
    /// for.
    async fn replying(label: &str, replies: Value) -> Self {
        Self::built(label, replies, Some(vec![quick(&["Hello."], 0)])).await
    }

    async fn built(label: &str, replies: Value, answers: Option<Vec<Answer>>) -> Self {
        let fixture = Fixture::new(label);
        bea(&fixture);
        let (chat, revision) = start(&fixture, BEA, json!({})).await;
        let data = fixture.data();
        let set = json!({
            "version": 2,
            "name": "Auto",
            "disableSend": false,
            "qrList": replies,
            "idIndex": 2,
        });
        data.write(
            &named(&data, Kind::QuickReplies, "Auto.json"),
            &mut set.to_string().as_bytes(),
        )
        .expect("the set is written");
        let mut settings = fixture.settings();
        settings["extension_settings"]["quickReplyV2"] = json!({
            "isEnabled": true,
            "config": {"setList": [{"set": "Auto", "isVisible": true}]},
        });
        let fake = match answers {
            Some(answers) => Some(Fake::start(answers).await),
            None => None,
        };
        let app = match &fake {
            Some(fake) => {
                settings["oai_settings"]["chat_completion_source"] = json!("openrouter");
                settings["oai_settings"]["openrouter_model"] = json!("openai/gpt-4o-mini");
                router(
                    Shared::new(fixture.data(), &fake.base).with_key_env([]),
                    Hosts::default(),
                )
            }
            None => fixture.app(),
        };
        data.write(&data.settings(), &mut settings.to_string().as_bytes())
            .expect("the settings are written");
        if fake.is_some() {
            let (status, body) = ask(
                app.clone(),
                "PUT",
                "/api/keys/openrouter",
                Some(json!({"key": "sk-or-v1-test"})),
            )
            .await;
            assert_eq!(status, StatusCode::OK, "{body}");
        }
        Self {
            fixture,
            app,
            chat,
            _fake: fake,
            revision,
        }
    }

    /// Reports the chat as opened, and answers what ran.
    async fn opened(&self) -> (StatusCode, Value) {
        ask(
            self.app.clone(),
            "POST",
            &route(BEA, &self.chat, "/opened"),
            None,
        )
        .await
    }

    /// Asks for a reply to `text`, and answers the events it streamed.
    async fn reply(&self, text: &str) -> Vec<(String, Value)> {
        let sent = json!({
            "revision": self.revision,
            "text": text,
            "model": "openai/gpt-4o-mini",
        });
        let answer = self
            .app
            .clone()
            .oneshot(posted(&route(BEA, &self.chat, "/reply"), &sent))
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

    /// The chat file as it is now.
    fn text(&self) -> String {
        let path = self
            .fixture
            .data()
            .file(Kind::Chats, &[BEA, &format!("{}.jsonl", self.chat)])
            .expect("a chat path");
        self.fixture.text(&path)
    }

    /// The chat's own variables, as the file holds them.
    fn variables(&self) -> Value {
        Chat::parse(&self.text())
            .header()
            .and_then(Header::metadata)
            .and_then(|metadata| metadata.get("variables"))
            .cloned()
            .unwrap_or(Value::Null)
    }

    /// The chat's variables once `key` is among them, which a run left to
    /// finish reaches a moment after the request that started it answered.
    async fn settled(&self, key: &str) -> Value {
        for _ in 0..400 {
            let found = self.variables();
            if found.get(key).is_some() {
                return found;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        self.variables()
    }
}

/// One quick reply, marked with `fields` and writing the chat variable
/// `label`.
fn reply(id: i64, label: &str, fields: Value) -> Value {
    let mut made = json!({
        "id": id,
        "label": label,
        "title": "",
        "message": format!("/setvar key={label} yes"),
        "contextList": [],
        "preventAutoExecute": false,
        "isHidden": false,
    });
    for (key, value) in fields.as_object().expect("an object") {
        made[key] = value.clone();
    }
    made
}

#[tokio::test]
async fn opening_a_chat_runs_the_startup_replies_once_and_the_chat_change_ones_each_time() {
    let scene = Scene::new(
        "qr-opened",
        json!([
            reply(1, "booted", json!({"executeOnStartup": true})),
            reply(2, "opened", json!({"executeOnChatChange": true})),
        ]),
    )
    .await;

    let (status, body) = scene.opened().await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["ran"], json!(["Auto.booted", "Auto.opened"]));
    assert_eq!(scene.variables()["booted"], json!("yes"));
    assert_eq!(scene.variables()["opened"], json!("yes"));

    let (status, body) = scene.opened().await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["ran"], json!(["Auto.opened"]));
}

#[tokio::test]
async fn opening_a_chat_no_file_carries_answers_404() {
    let scene = Scene::new(
        "qr-opened-missing",
        json!([reply(1, "opened", json!({"executeOnChatChange": true}))]),
    )
    .await;

    let (status, body) = ask(
        scene.app.clone(),
        "POST",
        &route(BEA, "Nowhere", "/opened"),
        None,
    )
    .await;

    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
}

#[tokio::test]
async fn a_world_info_entry_that_activates_runs_the_quick_reply_of_its_automation_id() {
    let scene = Scene::replying(
        "qr-automation",
        json!([reply(1, "automated", json!({"automationId": "castle"}))]),
    )
    .await;
    let data = scene.fixture.data();
    let world = json!({"entries": {
        "0": {"uid": 0, "key": ["castle"], "content": "The castle has a dragon gate.", "automationId": "castle"},
    }});
    data.write(
        &named(&data, Kind::Worlds, "Vault.json"),
        &mut world.to_string().as_bytes(),
    )
    .expect("the world is written");
    let mut settings = scene.fixture.settings();
    settings["world_info"] = json!({"globalSelect": ["Vault"]});
    data.write(&data.settings(), &mut settings.to_string().as_bytes())
        .expect("the settings are written");

    let streamed = scene.reply("Tell me about the castle.").await;

    assert_eq!(scene.settled("automated").await["automated"], json!("yes"));
    saved_after_them(&scene, &streamed);
}

#[tokio::test]
async fn a_reply_whose_quick_replies_write_the_chat_still_saves() {
    let scene = Scene::replying(
        "qr-writing-triggers",
        json!([
            reply(1, "before", json!({"executeBeforeGeneration": true})),
            reply(2, "user", json!({"executeOnUser": true})),
            reply(3, "ai", json!({"executeOnAi": true})),
        ]),
    )
    .await;

    let streamed = scene.reply("Hi.").await;

    let variables = scene.settled("ai").await;
    for key in ["before", "user", "ai"] {
        assert_eq!(variables[key], json!("yes"), "{key}: {variables}");
    }
    saved_after_them(&scene, &streamed);
}

#[tokio::test]
async fn a_quick_reply_that_wrote_the_chat_and_then_failed_leaves_the_reply_saving() {
    let mut failing = reply(1, "user", json!({"executeOnUser": true}));
    failing["message"] = json!("/setvar key=user yes | /abort");
    let scene = Scene::replying("qr-failing-trigger", json!([failing])).await;

    let streamed = scene.reply("Hi.").await;

    assert_eq!(scene.settled("user").await["user"], json!("yes"));
    saved_after_them(&scene, &streamed);
}

#[tokio::test]
async fn a_reply_the_route_refuses_runs_no_before_generation_reply() {
    let scene = Scene::replying(
        "qr-refused-reply",
        json!([reply(1, "before", json!({"executeBeforeGeneration": true}))]),
    )
    .await;
    let unchanged = scene.text();

    let sent = json!({"revision": scene.revision, "kind": "quiet", "text": "", "model": "openai/gpt-4o-mini"});
    let answer = scene
        .app
        .clone()
        .oneshot(posted(&route(BEA, &scene.chat, "/reply"), &sent))
        .await
        .expect("an answer");

    assert_eq!(answer.status(), StatusCode::BAD_REQUEST);
    assert_eq!(scene.text(), unchanged);
}

/// The reply keeps what the person sent, as SillyTavern does, and says why
/// it could not be written; the quick reply that would have run before the
/// generation does not, since there is no generation.
#[tokio::test]
async fn a_reply_with_no_key_runs_no_before_generation_reply() {
    let mut writing = reply(1, "before", json!({"executeBeforeGeneration": true}));
    writing["message"] = json!("/send hello");
    let scene = Scene::replying("qr-no-key", json!([writing])).await;
    let (status, _) = ask(scene.app.clone(), "DELETE", "/api/keys/openrouter", None).await;
    assert_eq!(status, StatusCode::OK);

    let streamed = scene.reply("Hi.").await;

    let (_, done) = streamed
        .iter()
        .find(|(name, _)| name == "done")
        .expect("a done event");
    assert_eq!(done["finish"], "failed");
    assert!(
        done["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("no API key"),
        "{done}"
    );
    let text = scene.text();
    assert!(text.contains("Hi."), "the message was dropped: {text}");
    assert!(!text.contains("hello"), "the quick reply ran: {text}");
}

/// The reply ended without an error, its text is in the chat, and the
/// revision `done` hands back is the file's, so the next edit is not refused.
fn saved_after_them(scene: &Scene, streamed: &[(String, Value)]) {
    let (_, done) = streamed
        .iter()
        .find(|(name, _)| name == "done")
        .expect("a done event");
    assert_eq!(done["error"], Value::Null, "{done}");
    let text = scene.text();
    assert!(text.contains("Hello."), "the reply was not saved: {text}");
    assert_eq!(
        done["revision"],
        Revision::of(text.as_bytes()).as_str(),
        "{done}"
    );
}

#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl io::Write for Log {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().expect("the log").write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn a_failed_quick_reply_logs_what_failed_and_none_of_the_chat() {
    let mut aborting = reply(1, "aborting", json!({"executeOnChatChange": true}));
    aborting["message"] = json!("/abort secret words: {{lastMessage}}");
    let mut unknown = reply(2, "unknown", json!({"executeOnChatChange": true}));
    unknown["message"] = json!("/no-such-secret-command");
    let scene = Scene::new("qr-log", json!([aborting, unknown])).await;
    let log = Log::default();
    let writer = log.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();

    let listening = tracing::subscriber::set_default(subscriber);
    let (status, body) = scene.opened().await;
    drop(listening);

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["ran"], json!([]));
    let bytes = log.0.lock().expect("the log").clone();
    let logged = String::from_utf8(bytes).expect("utf-8");
    assert!(
        logged.contains(r#"kind="aborted" position=None"#),
        "{logged}"
    );
    assert!(
        logged.contains(r#"kind="unreadable" position=Some((1, "#),
        "{logged}"
    );
    assert!(!logged.contains("secret"), "{logged}");
}
