use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use taverne::format::chat::Chat;
use taverne::store::data_dir::Kind;
use tower::ServiceExt;

use super::{BEA, bea, route, start};
use crate::{Fixture, ask};

pub(crate) mod fake;
mod kinds;
mod media;
mod options;
pub(crate) mod vectors;

pub(crate) use fake::events;
use fake::{Answer, Fake, data, reply};

pub(crate) const MODEL: &str = "openai/gpt-4o-mini";

const QUICK: Duration = Duration::from_millis(2);

/// A chat with Bea, on its greeting, and an app that asks `fake` for replies
/// with a key set.
struct Scene {
    fixture: Fixture,
    fake: Fake,
    app: Router,
    chat: String,
}

impl Scene {
    async fn new(label: &str, answers: Vec<Answer>) -> (Self, String) {
        let fixture = Fixture::new(label);
        bea(&fixture);
        let (chat, revision) = start(&fixture, BEA, json!({})).await;
        let fake = Fake::start(answers).await;
        let app = fixture.app_asking(&fake.base);
        let (status, _) = ask(
            app.clone(),
            "PUT",
            "/api/keys/openrouter",
            Some(json!({"key": "sk-or-v1-test"})),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        (
            Self {
                fixture,
                fake,
                app,
                chat,
            },
            revision,
        )
    }

    fn path(&self, rest: &str) -> String {
        route(BEA, &self.chat, rest)
    }

    /// The chat file as it now stands.
    fn file(&self) -> Chat {
        let path = self
            .fixture
            .data()
            .file(Kind::Chats, &[BEA, &format!("{}.jsonl", self.chat)])
            .unwrap();
        Chat::parse(&self.fixture.text(&path))
    }

    fn texts(&self) -> Vec<String> {
        self.file()
            .messages()
            .map(|message| message.text().to_owned())
            .collect()
    }

    /// Runs `script` in the chat and reads its stream to the end, on the
    /// same server the replies go to, so that what the run keeps in memory
    /// the next reply sees.
    async fn script(&self, script: &str) -> Vec<(String, Value)> {
        let answer = self
            .app
            .clone()
            .oneshot(posted(&self.path("/script"), &json!({"script": script})))
            .await
            .unwrap();
        assert_eq!(answer.status(), StatusCode::OK);
        let bytes = answer.into_body().collect().await.unwrap().to_bytes();
        events(std::str::from_utf8(&bytes).unwrap())
    }

    /// Asks for a reply and reads its stream to the end.
    async fn reply(&self, sent: Value) -> Vec<(String, Value)> {
        let answer = self
            .app
            .clone()
            .oneshot(posted(&self.path("/reply"), &sent))
            .await
            .unwrap();
        assert_eq!(answer.status(), StatusCode::OK);
        let bytes = answer.into_body().collect().await.unwrap().to_bytes();
        events(std::str::from_utf8(&bytes).unwrap())
    }
}

pub(crate) fn posted(path: &str, sent: &Value) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri(path)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(sent.to_string()))
        .unwrap()
}

fn done(events: &[(String, Value)]) -> &Value {
    let (name, data) = events.last().expect("an event");
    assert_eq!(name, "done", "{events:?}");
    data
}

pub(crate) fn streamed(events: &[(String, Value)]) -> String {
    events
        .iter()
        .filter(|(name, _)| name == "text")
        .map(|(_, data)| data["text"].as_str().unwrap())
        .collect()
}

pub(crate) fn quick(texts: &[&str], cached: u64) -> Answer {
    Answer::Stream {
        pieces: reply(texts, cached),
        pause: QUICK,
    }
}

#[tokio::test]
async fn sends_a_message_and_saves_the_streamed_reply_with_its_tokens() {
    let (scene, revision) = Scene::new("reply-send", vec![quick(&["Hello", " again."], 100)]).await;

    let events = scene
        .reply(json!({"revision": revision, "text": "Hi, {{char}}.", "model": MODEL}))
        .await;

    assert_eq!(events[0].0, "saved");
    assert_eq!(events[0].1["index"], 1);
    assert_eq!(streamed(&events), "Hello again.");
    let done = done(&events);
    assert_eq!(done["finish"], "stop");
    assert_eq!(done["index"], 2);
    assert_eq!(
        done["usage"],
        json!({"prompt": 120, "cached": 100, "completion": 9})
    );
    assert_eq!(done["message"]["mes"], "Hello again.");
    assert_eq!(done["message"]["extra"]["usage"]["cached"], 100);
    assert_eq!(
        scene.texts(),
        ["Hello, Ada Lovelace.", "Hi, Bea.", "Hello again."]
    );
    let chat = scene.file();
    assert!(chat.message(1).unwrap().speaker().is_user());
    assert!(!chat.message(2).unwrap().speaker().is_user());
    let sent = &scene.fake.bodies()[0];
    assert_eq!(sent["model"], MODEL);
    let messages = sent["messages"].as_array().unwrap();
    assert_eq!(messages.last().unwrap()["content"], "Hi, Bea.");
    let (status, page) = ask(scene.app.clone(), "GET", &scene.path(""), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["revision"], done["revision"]);
}

#[tokio::test]
async fn regenerates_swipes_and_continues_the_last_reply() {
    let answers = vec![
        quick(&["First."], 0),
        quick(&["Second."], 0),
        quick(&["Third."], 0),
        quick(&["And more."], 0),
    ];
    let (scene, revision) = Scene::new("reply-again", answers).await;
    let sent = scene
        .reply(json!({"revision": revision, "text": "Hi.", "model": MODEL}))
        .await;
    let revision = done(&sent)["revision"].clone();

    let regenerated = scene
        .reply(json!({"revision": revision, "kind": "regenerate", "model": MODEL}))
        .await;
    assert_eq!(scene.texts(), ["Hello, Ada Lovelace.", "Hi.", "Second."]);
    let asked = &scene.fake.bodies()[1]["messages"];
    assert_eq!(
        asked.as_array().unwrap().last().unwrap()["content"],
        "Hi.",
        "the reply being replaced is not in the prompt"
    );

    let revision = done(&regenerated)["revision"].clone();
    let swiped = scene
        .reply(json!({"revision": revision, "kind": "swipe", "model": MODEL}))
        .await;
    assert_eq!(done(&swiped)["swipe"], 1);
    let chat = scene.file();
    let last = chat.message(2).unwrap();
    assert_eq!(last.text(), "Third.");
    assert_eq!(last.swipe_count(), 2);
    assert_eq!(last.swipe(0), Some("Second."));
    assert_eq!(last.shown_swipe(), Some(1));
    assert_eq!(chat.len(), 3);

    let revision = done(&swiped)["revision"].clone();
    let continued = scene
        .reply(json!({"revision": revision, "kind": "continue", "model": MODEL}))
        .await;
    assert_eq!(done(&continued)["index"], 2);
    assert_eq!(
        scene.texts(),
        ["Hello, Ada Lovelace.", "Hi.", "Third. And more."]
    );
    assert_eq!(
        scene.file().message(2).unwrap().extra().unwrap()["model"],
        MODEL
    );
    let asked = scene.fake.bodies()[3]["messages"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(asked[asked.len() - 2]["content"], "Third.");
    assert_eq!(
        asked.last().unwrap()["content"],
        "[Continue your last message without repeating its original content.]"
    );
}

/// A stream that goes on long enough for a test to act in the middle of it.
pub(crate) fn slow() -> Answer {
    let texts: Vec<String> = (0..200).map(|index| format!("w{index} ")).collect();
    let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
    Answer::Stream {
        pieces: reply(&texts, 0),
        pause: Duration::from_millis(20),
    }
}

#[tokio::test]
async fn a_stopped_reply_keeps_what_arrived() {
    let (scene, revision) = Scene::new("reply-stop", vec![slow()]).await;
    let answer = scene
        .app
        .clone()
        .oneshot(posted(
            &scene.path("/reply"),
            &json!({"revision": revision, "text": "Talk.", "model": MODEL}),
        ))
        .await
        .unwrap();
    let mut body = answer.into_body();
    let mut read = String::new();
    while !read.contains("event: text") {
        let frame = body.frame().await.unwrap().unwrap();
        read.push_str(std::str::from_utf8(frame.data_ref().unwrap()).unwrap());
    }

    let (status, _) = ask(scene.app.clone(), "DELETE", &scene.path("/reply"), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let rest = body.collect().await.unwrap().to_bytes();
    read.push_str(std::str::from_utf8(&rest).unwrap());
    let events = events(&read);
    let done = done(&events);
    assert_eq!(done["finish"], "stopped");
    let kept = streamed(&events);
    assert!(kept.starts_with("w0 "), "{kept}");
    assert!(!kept.contains("w199"), "the reply ran to its end");
    assert_eq!(scene.texts().last().unwrap(), kept.trim());
    let (status, _) = ask(scene.app.clone(), "DELETE", &scene.path("/reply"), None).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "nothing is under way any more"
    );
}

#[tokio::test]
async fn a_reader_that_goes_away_mid_stream_leaves_the_whole_reply_in_the_chat() {
    let (scene, revision) = Scene::new("reply-gone", vec![slow()]).await;
    let answer = scene
        .app
        .clone()
        .oneshot(posted(
            &scene.path("/reply"),
            &json!({"revision": revision, "text": "Talk.", "model": MODEL}),
        ))
        .await
        .unwrap();
    let mut body = answer.into_body();
    let mut read = String::new();
    while !read.contains("event: text") {
        let frame = body.frame().await.unwrap().unwrap();
        read.push_str(std::str::from_utf8(frame.data_ref().unwrap()).unwrap());
    }

    drop(body);

    let mut texts = scene.texts();
    for _ in 0..1000 {
        if texts.len() == 3 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
        texts = scene.texts();
    }
    assert_eq!(texts.len(), 3, "{texts:?}");
    assert_eq!(texts[1], "Talk.");
    assert!(texts[2].starts_with("w0 ") && texts[2].ends_with("w199"));
    let (status, _) = ask(scene.app.clone(), "DELETE", &scene.path("/reply"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_model_error_mid_stream_keeps_the_text_before_it_and_says_what_failed() {
    let pieces = vec![
        data(&json!({"choices": [{"delta": {"content": "Half a"}}]})),
        data(&json!({"error": {"code": 502, "message": "the upstream fell over"}})),
    ];
    let (scene, revision) = Scene::new(
        "reply-error",
        vec![Answer::Stream {
            pieces,
            pause: QUICK,
        }],
    )
    .await;

    let events = scene
        .reply(json!({"revision": revision, "text": "Go on.", "model": MODEL}))
        .await;

    let done = done(&events);
    assert_eq!(done["finish"], "failed");
    assert_eq!(done["error"]["code"], "upstream");
    assert!(
        done["error"]["message"]
            .as_str()
            .unwrap()
            .contains("fell over"),
        "{done}"
    );
    assert_eq!(scene.texts(), ["Hello, Ada Lovelace.", "Go on.", "Half a"]);
}

#[tokio::test]
async fn a_refused_request_keeps_the_users_message_and_adds_no_reply() {
    let refused = json!({"error": {"code": 402, "message": "no credit"}}).to_string();
    let (scene, revision) = Scene::new("reply-refused", vec![Answer::Body(402, refused)]).await;

    let events = scene
        .reply(json!({"revision": revision, "text": "Hello?", "model": MODEL}))
        .await;

    let done = done(&events);
    assert_eq!(done["finish"], "failed");
    assert!(done["index"].is_null());
    assert_eq!(scene.texts(), ["Hello, Ada Lovelace.", "Hello?"]);
    assert_eq!(done["revision"], events[0].1["revision"]);
}

/// SillyTavern keeps what the person wrote when the generation after it
/// fails, so a send that names no model leaves the message in the chat and
/// fails the reply, rather than turning the whole request down.
#[tokio::test]
async fn a_send_with_no_model_chosen_keeps_the_users_message_and_asks_nobody() {
    let (scene, revision) = Scene::new("reply-no-model", Vec::new()).await;

    let events = scene
        .reply(json!({"revision": revision, "text": "hello"}))
        .await;

    assert_eq!(events[0].0, "saved");
    let done = done(&events);
    assert_eq!(done["finish"], "failed");
    assert_eq!(done["error"]["code"], "bad_request");
    assert_eq!(
        done["error"]["message"],
        "no model is chosen: pick one from the model list"
    );
    assert!(done["index"].is_null());
    assert_eq!(scene.texts(), ["Hello, Ada Lovelace.", "hello"]);
    assert!(scene.fake.bodies().is_empty(), "no model was asked");

    let (status, failed) = ask(
        scene.app.clone(),
        "POST",
        &scene.path("/reply/prompt"),
        Some(json!({"revision": done["revision"], "text": "hello"})),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "a dry run keeps nothing, so it turns the request down: {failed}"
    );
}

#[tokio::test]
async fn a_send_with_no_key_set_keeps_the_users_message_too() {
    let (scene, revision) = Scene::new("reply-no-key", Vec::new()).await;
    let (status, _) = ask(scene.app.clone(), "DELETE", "/api/keys/openrouter", None).await;
    assert_eq!(status, StatusCode::OK);

    let events = scene
        .reply(json!({"revision": revision, "text": "hello", "model": MODEL}))
        .await;

    let done = done(&events);
    assert_eq!(done["finish"], "failed");
    assert!(
        done["error"]["message"]
            .as_str()
            .unwrap()
            .contains("no API key"),
        "{done}"
    );
    assert_eq!(scene.texts(), ["Hello, Ada Lovelace.", "hello"]);
    assert!(scene.fake.bodies().is_empty(), "no model was asked");
}

#[tokio::test]
async fn the_dry_run_shows_the_messages_the_real_run_sends() {
    let (scene, revision) = Scene::new("reply-dry", vec![quick(&["Hi."], 0)]).await;
    let sent = json!({"revision": revision, "text": "Hi, Bea.", "model": MODEL});

    let (status, prompt) = ask(
        scene.app.clone(),
        "POST",
        &scene.path("/reply/prompt"),
        Some(sent.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{prompt}");
    assert_eq!(
        scene.texts(),
        ["Hello, Ada Lovelace."],
        "a dry run changes nothing"
    );
    assert!(scene.fake.bodies().is_empty(), "a dry run asks no model");
    let shown = prompt["messages"].as_array().unwrap();
    assert_eq!(
        shown.last().unwrap()["source"],
        json!({"kind": "chat_message", "index": 1})
    );
    assert!(prompt["tokens"].as_u64().unwrap() > 0);

    scene.reply(sent).await;

    let real: Vec<Value> = scene.fake.bodies()[0]["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|message| json!({"role": message["role"], "content": message["content"]}))
        .collect();
    let dry: Vec<Value> = shown
        .iter()
        .map(|message| json!({"role": message["role"], "content": message["content"]}))
        .collect();
    assert_eq!(dry, real);
}

#[tokio::test]
async fn a_stale_revision_or_a_second_reply_at_once_is_refused() {
    let (scene, revision) = Scene::new("reply-refuse", vec![slow()]).await;

    let (status, _) = ask(
        scene.app.clone(),
        "POST",
        &scene.path("/reply"),
        Some(json!({"revision": "0000", "text": "x", "model": MODEL})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    let first = scene
        .app
        .clone()
        .oneshot(posted(
            &scene.path("/reply"),
            &json!({"revision": revision, "text": "One.", "model": MODEL}),
        ))
        .await
        .unwrap();
    assert_eq!(first.status(), StatusCode::OK);
    let (status, body) = ask(
        scene.app.clone(),
        "POST",
        &scene.path("/reply"),
        Some(json!({"revision": revision, "kind": "regenerate", "model": MODEL})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    drop(first);
}

/// The indices of the messages a request marks for the provider's cache.
fn marked(body: &Value) -> Vec<usize> {
    body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .filter(|(_, message)| message["content"][0]["cache_control"].is_object())
        .map(|(index, _)| index)
        .collect()
}

/// What OpenRouter is sent, without the marks, to hold one turn's prefix
/// against the next.
fn plain(body: &Value) -> Vec<Value> {
    body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|message| {
            let content = message["content"]
                .as_str()
                .map_or_else(|| message["content"][0]["text"].clone(), Value::from);
            json!({"role": message["role"], "content": content})
        })
        .collect()
}

const CLAUDE: &str = "anthropic/claude-sonnet-4.5";

/// Three turns with an `anthropic/` model, each answered on the revision the
/// one before left. Answers each request body and each `done.cache_break`.
async fn three_turns(scene: &Scene, revision: String) -> (Vec<Value>, Vec<Value>) {
    let mut revision = Value::from(revision);
    let mut cache_breaks = Vec::new();
    for text in ["First.", "Second.", "Third."] {
        let events = scene
            .reply(json!({"revision": revision, "text": text, "model": CLAUDE}))
            .await;
        revision = done(&events)["revision"].clone();
        cache_breaks.push(done(&events)["cache_break"].clone());
    }
    (scene.fake.bodies(), cache_breaks)
}

fn three_answers() -> Vec<Answer> {
    vec![
        quick(&["One."], 0),
        quick(&["Two."], 80),
        quick(&["Three."], 90),
    ]
}

/// An `anthropic/` model caches only what a request marks, so each turn marks
/// the system prompts and a place in the history, and the next turn starts
/// with every message up to the deepest of those marks unchanged and marks it
/// again, which is the prefix the provider reads back.
#[tokio::test]
async fn each_turn_marks_the_prefix_the_next_turn_starts_with() {
    let (scene, revision) = Scene::new("reply-cache", three_answers()).await;
    let (status, locked) = ask(
        scene.app.clone(),
        "PUT",
        &scene.path("/persona"),
        Some(json!({"avatar": "user-default.png"})),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{locked}");
    let (_, page) = ask(scene.app.clone(), "GET", &scene.path(""), None).await;
    let revision = page["revision"].as_str().unwrap_or(&revision).to_owned();

    let (bodies, cache_breaks) = three_turns(&scene, revision).await;

    for pair in bodies.windows(2) {
        let (before, now) = (&pair[0], &pair[1]);
        let deepest = *marked(before).last().expect("a mark");
        assert_eq!(plain(now)[..=deepest], plain(before)[..=deepest]);
        assert!(marked(now).contains(&deepest), "{:?}", marked(now));
    }
    let system = plain(&bodies[0])
        .iter()
        .take_while(|message| message["role"] == "system")
        .count();
    assert!(
        marked(&bodies[0]).contains(&(system - 1)),
        "the system prompts the request opens with are marked"
    );
    assert_eq!(cache_breaks, [Value::Null, Value::Null, Value::Null]);
}

/// A persona description injected at a depth moves with the chat, so the
/// prompt stops starting with the one before ahead of the deepest mark, and
/// the reply says where.
#[tokio::test]
async fn a_text_injected_at_a_depth_is_reported_as_a_cache_break() {
    let (scene, revision) = Scene::new("reply-cache-break", three_answers()).await;

    let (_, cache_breaks) = three_turns(&scene, revision).await;

    assert!(
        cache_breaks[0].is_null(),
        "the first turn has nothing to hold against"
    );
    let reported: Vec<&Value> = cache_breaks
        .iter()
        .filter(|found| !found.is_null())
        .collect();
    assert!(!reported.is_empty(), "{cache_breaks:?}");
    assert!(
        reported
            .iter()
            .any(|found| found["was"]["kind"] == "at_depth" || found["now"]["kind"] == "at_depth"),
        "{reported:?}"
    );
}

/// The regex scripts rewrite the user's message and the reply as they are
/// stored, and a prompt-only script rewrites the prompt and leaves the chat
/// alone.
#[tokio::test]
async fn regex_scripts_rewrite_what_is_stored_and_what_is_sent() {
    let (scene, revision) = Scene::new("reply-regex", vec![quick(&["A colour."], 0)]).await;
    let data = scene.fixture.data();
    let mut settings = taverne::store::settings::file::Settings::read(&data).unwrap();
    settings.set(
        &["extension_settings", "regex"],
        json!([
            {"id": "a", "scriptName": "spelling", "findRegex": "/colour/g", "replaceString": "color", "placement": [1, 2]},
            {"id": "c", "scriptName": "speaker", "findRegex": "/^My/", "replaceString": "{{user}}: My", "placement": [1]},
            {"id": "b", "scriptName": "hush", "findRegex": "/secret/g", "replaceString": "[redacted]", "placement": [1], "promptOnly": true},
        ]),
    );
    settings.save(&data).unwrap();

    let events = scene
        .reply(json!({"revision": revision, "text": "My colour is secret.", "model": MODEL}))
        .await;

    assert_eq!(done(&events)["message"]["mes"], "A color.");
    assert_eq!(
        scene.texts(),
        [
            "Hello, Ada Lovelace.",
            "Ada Lovelace: My color is secret.",
            "A color."
        ]
    );
    let sent = scene.fake.bodies()[0]["messages"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(
        sent.last().unwrap()["content"],
        "Ada Lovelace: My color is [redacted]."
    );
}
