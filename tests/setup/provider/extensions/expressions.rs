use std::io::{Cursor, Write};
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use image::{ImageFormat, Rgb, RgbImage};
use serde_json::{Value, json};
use taverne::format::chat::Chat;
use taverne::store::data_dir::Kind;
use tower::ServiceExt;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use crate::chats::reply::fake::{Answer, Fake, reply};
use crate::chats::reply::posted;
use crate::chats::{BEA, bea, route, said, start};
use crate::{Fixture, ask, delete, fetch, get, put, send};

/// A chat with Bea on its greeting, an app that asks `fake` for the
/// classifier's answers, and a key set.
struct Scene {
    fixture: Fixture,
    fake: Fake,
    app: Router,
    chat: String,
}

impl Scene {
    async fn new(label: &str, answers: Vec<&str>) -> Self {
        Self::answering(label, answers.into_iter().map(quick).collect()).await
    }

    async fn answering(label: &str, answers: Vec<Answer>) -> Self {
        let fixture = Fixture::new(label);
        bea(&fixture);
        let (chat, _) = start(&fixture, BEA, json!({})).await;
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
        model(&fixture, "openai/gpt-4o-mini");
        Self {
            fixture,
            fake,
            app,
            chat,
        }
    }

    async fn settings(&self, changed: Value) {
        let (status, _) = put(self.app.clone(), "/api/expressions/settings", changed).await;
        assert_eq!(status, StatusCode::OK);
    }

    async fn classify(&self, sent: Value) -> (StatusCode, Value) {
        ask(
            self.app.clone(),
            "POST",
            &route(BEA, &self.chat, "/expression"),
            Some(sent),
        )
        .await
    }

    /// The chat's revision now.
    async fn revision(&self) -> String {
        let (status, page) = get(self.app.clone(), &route(BEA, &self.chat, "")).await;
        assert_eq!(status, StatusCode::OK, "{page}");
        page["revision"].as_str().expect("a revision").to_owned()
    }

    /// The labels the instruction offered the classifier, from the prompt the
    /// fake was sent.
    fn offered(&self) -> String {
        let sent = self.fake.bodies();
        let messages = sent
            .first()
            .expect("one request")
            .get("messages")
            .and_then(Value::as_array)
            .expect("the prompt")
            .clone();
        messages
            .last()
            .expect("an instruction")
            .get("content")
            .and_then(Value::as_str)
            .expect("its text")
            .to_owned()
    }

    async fn upload(&self, sprite: &str, format: ImageFormat) -> (StatusCode, Value) {
        let path = format!("/api/characters/{BEA}/sprites/{sprite}");
        let (status, _, bytes) =
            send(self.app.clone(), "PUT", &path, "image/png", picture(format)).await;
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }
}

/// One answer the fake streams in a piece, which is what a classification
/// reads.
fn quick(answer: &str) -> Answer {
    Answer::Stream {
        pieces: reply(&[answer], 0),
        pause: Duration::from_millis(1),
    }
}

/// Names the model the preset asks replies of, which the shipped preset
/// leaves at the website's own.
fn model(fixture: &Fixture, name: &str) {
    let path = fixture
        .data()
        .file(Kind::OpenAiSettings, &["Default.json"])
        .expect("the preset path");
    let mut preset: Value = serde_json::from_str(&fixture.text(&path)).expect("the preset");
    preset["openrouter_model"] = json!(name);
    std::fs::write(&path, preset.to_string()).expect("the preset is written");
}

/// Writes a key under `extension_settings.expressions` by hand, as
/// SillyTavern would have left it.
fn plant(fixture: &Fixture, key: &str, value: Value) {
    let path = fixture.data().settings();
    let mut settings: Value = serde_json::from_str(&fixture.text(&path)).expect("the settings");
    settings["extension_settings"]["expressions"] = json!({ key: value });
    std::fs::write(&path, settings.to_string()).expect("the settings are written");
}

/// How many messages the chat holds.
fn messages(fixture: &Fixture, chat: &str) -> usize {
    let path = fixture
        .data()
        .file(Kind::Chats, &[BEA, &format!("{chat}.jsonl")])
        .expect("a chat path");
    Chat::parse(&fixture.text(&path)).len()
}

fn picture(format: ImageFormat) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    RgbImage::from_pixel(1, 1, Rgb([7, 7, 7]))
        .write_to(&mut out, format)
        .expect("a picture");
    out.into_inner()
}

fn pack(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in files {
        out.start_file(*name, SimpleFileOptions::default())
            .expect("an entry");
        out.write_all(bytes).expect("the entry's bytes");
    }
    out.finish().expect("a finished archive").into_inner()
}

fn labels(listed: &Value) -> Vec<(String, String)> {
    listed
        .as_array()
        .expect("the sprites")
        .iter()
        .map(|sprite| {
            (
                sprite["label"].as_str().expect("a label").to_owned(),
                sprite["name"].as_str().expect("a name").to_owned(),
            )
        })
        .collect()
}

#[tokio::test]
async fn uploads_lists_shows_and_deletes_a_sprite() {
    let scene = Scene::new("expressions-sprites", vec![]).await;
    let path = format!("/api/characters/{BEA}/sprites");

    let (status, listed) = get(scene.app.clone(), &path).await;
    assert_eq!((status, listed), (StatusCode::OK, json!([])));

    let (status, written) = scene.upload("joy", ImageFormat::Jpeg).await;
    assert_eq!(status, StatusCode::OK, "{written}");
    assert_eq!(written["label"], "joy");
    assert_eq!(written["name"], "joy");
    assert!(written["version"].as_u64().unwrap_or_default() > 0);

    let (status, listed) = get(scene.app.clone(), &path).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(labels(&listed), [("joy".to_owned(), "joy".to_owned())]);

    let (status, headers, bytes) = fetch(scene.app.clone(), &format!("{path}/joy")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "image/jpeg");
    assert_eq!(bytes.as_ref(), picture(ImageFormat::Jpeg).as_slice());

    let (status, _) = delete(scene.app.clone(), &format!("{path}/joy")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, listed) = get(scene.app.clone(), &path).await;
    assert_eq!(listed, json!([]));
    let (status, _) = delete(scene.app.clone(), &format!("{path}/joy")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn uploads_a_sprite_pack_as_one_zip() {
    let scene = Scene::new("expressions-pack", vec![]).await;
    let path = format!("/api/characters/{BEA}/sprites");
    let png = picture(ImageFormat::Png);
    let zip = pack(&[
        ("joy.png", png.as_slice()),
        ("joy-1.png", png.as_slice()),
        ("notes.txt", b"not a picture"),
    ]);

    let (status, _, bytes) = send(scene.app.clone(), "POST", &path, "application/zip", zip).await;

    assert_eq!(status, StatusCode::OK);
    let written: Value = serde_json::from_slice(&bytes).expect("the sprites");
    assert_eq!(
        labels(&written),
        [
            ("joy".to_owned(), "joy".to_owned()),
            ("joy".to_owned(), "joy-1".to_owned()),
        ]
    );
    let (_, listed) = get(scene.app.clone(), &path).await;
    assert_eq!(labels(&listed).len(), 2);

    let (status, _, body) = send(
        scene.app.clone(),
        "POST",
        &path,
        "application/zip",
        b"not a zip".to_vec(),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        String::from_utf8_lossy(&body).contains("no zip"),
        "{}",
        String::from_utf8_lossy(&body)
    );
}

#[tokio::test]
async fn a_body_that_is_no_picture_taverne_shows_is_turned_down() {
    let scene = Scene::new("expressions-not-a-picture", vec![]).await;

    let (status, _, body) = send(
        scene.app.clone(),
        "PUT",
        &format!("/api/characters/{BEA}/sprites/joy"),
        "image/svg+xml",
        b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>".to_vec(),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        String::from_utf8_lossy(&body).contains("is none of those"),
        "{}",
        String::from_utf8_lossy(&body)
    );
}

#[tokio::test]
async fn the_settings_are_kept_where_sillytavern_keeps_them() {
    let scene = Scene::new("expressions-settings", vec![]).await;
    plant(&scene.fixture, "showDefault", json!(true));

    let (status, shown) = get(scene.app.clone(), "/api/expressions/settings").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(shown["api"], 99, "no classifier runs until one is picked");
    assert!(
        shown["llmPrompt"]
            .as_str()
            .expect("the prompt")
            .contains("{{labels}}"),
        "{shown}"
    );
    assert_eq!(shown["custom"], json!([]));
    assert_eq!(shown["allowMultiple"], true);

    scene
        .settings(json!({"api": 2, "custom": ["Smug"], "fallback_expression": "neutral"}))
        .await;

    let (_, shown) = get(scene.app.clone(), "/api/expressions/settings").await;
    assert_eq!(shown["api"], 2);
    assert_eq!(shown["custom"], json!(["smug"]));
    assert_eq!(shown["fallback_expression"], "neutral");
    assert_eq!(
        scene.fixture.settings()["extension_settings"]["expressions"]["api"],
        2,
        "the file holds them under SillyTavern's own key"
    );
    assert_eq!(
        scene.fixture.settings()["extension_settings"]["expressions"]["showDefault"],
        true,
        "a key taverne knows nothing about stays as it was"
    );

    let (status, _) = put(
        scene.app.clone(),
        "/api/expressions/settings",
        json!({"api": "two"}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn the_answer_names_each_setting_the_schema_names() {
    let fixture = Fixture::new("expressions-settings-schema");

    let (_, settings) = get(fixture.app(), "/api/expressions/settings").await;
    let (_, document) = get(fixture.app(), "/api/openapi.json").await;

    let mut named: Vec<&String> =
        document["components"]["schemas"]["expressions.Settings"]["properties"]
            .as_object()
            .expect("the schema's properties")
            .keys()
            .collect();
    let mut answered: Vec<&String> = settings.as_object().expect("the settings").keys().collect();
    named.sort();
    answered.sort();
    assert_eq!(
        answered, named,
        "the defaults and the schema are one list of keys"
    );
}

#[tokio::test]
async fn classifies_the_last_message_by_the_first_label_the_answer_names() {
    let scene = Scene::new("expressions-classify", vec!["Bea sounds like joy to me."]).await;
    scene.settings(json!({"api": 2})).await;

    let (status, classified) = scene.classify(json!({})).await;

    assert_eq!(status, StatusCode::OK, "{classified}");
    assert_eq!(classified["label"], "joy");
    let offered = scene.offered();
    assert!(
        offered.starts_with("Classify the emotional tone of the latest message."),
        "{offered}"
    );
    assert!(
        offered.ends_with("\"admiration\", \"amusement\", \"anger\", \"annoyance\", \"approval\", \"caring\", \"confusion\", \"curiosity\", \"desire\", \"disappointment\", \"disapproval\", \"disgust\", \"embarrassment\", \"excitement\", \"fear\", \"gratitude\", \"grief\", \"joy\", \"love\", \"nervousness\", \"optimism\", \"pride\", \"realization\", \"relief\", \"remorse\", \"sadness\", \"surprise\", \"neutral\""),
        "{offered}"
    );
    assert_eq!(
        messages(&scene.fixture, &scene.chat),
        1,
        "the chat keeps neither the question nor the answer"
    );
}

#[tokio::test]
async fn an_answer_that_names_no_label_falls_back() {
    let scene = Scene::new("expressions-fallback", vec!["I would rather not say."]).await;
    scene
        .settings(json!({"api": 2, "fallback_expression": "neutral"}))
        .await;

    let (status, classified) = scene.classify(json!({})).await;

    assert_eq!(
        (status, classified["label"].clone()),
        (StatusCode::OK, json!("neutral"))
    );
}

#[tokio::test]
async fn an_answer_that_names_no_label_without_a_fallback_names_nothing() {
    let scene = Scene::new("expressions-no-fallback", vec!["I would rather not say."]).await;
    scene.settings(json!({"api": 2})).await;

    let (status, classified) = scene.classify(json!({})).await;

    assert_eq!(
        (status, classified["label"].clone()),
        (StatusCode::OK, Value::Null)
    );
}

#[tokio::test]
async fn only_the_labels_the_character_has_sprites_for_are_offered() {
    let scene = Scene::new("expressions-filtered", vec!["It is hard to tell: sadness."]).await;
    scene.upload("sadness-2", ImageFormat::Png).await;
    scene.upload("smug", ImageFormat::Png).await;
    scene
        .settings(json!({"api": 2, "filterAvailable": true, "custom": ["smug"]}))
        .await;

    let (status, classified) = scene.classify(json!({})).await;

    assert_eq!(status, StatusCode::OK, "{classified}");
    assert_eq!(classified["label"], "sadness");
    let offered = scene.offered();
    assert!(offered.ends_with("\"sadness\", \"smug\""), "{offered}");
}

#[tokio::test]
async fn a_classifier_taverne_does_not_run_is_turned_down_without_asking_the_model() {
    let scene = Scene::new("expressions-off", vec![]).await;

    let (status, failure) = scene.classify(json!({})).await;

    assert_eq!(status, StatusCode::BAD_REQUEST, "{failure}");
    assert!(scene.fake.bodies().is_empty(), "no model was asked");

    scene.settings(json!({"api": 0})).await;
    let (status, _) = scene.classify(json!({})).await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "the local classifier is not one taverne runs"
    );
    assert!(scene.fake.bodies().is_empty());
}

#[tokio::test]
async fn an_older_message_is_classified_on_the_story_up_to_it() {
    let scene = Scene::new("expressions-index", vec!["anger"]).await;
    scene.settings(json!({"api": 2})).await;
    let (status, added) = ask(
        scene.app.clone(),
        "POST",
        &route(BEA, &scene.chat, "/messages"),
        Some(said(&scene.revision().await, "What a day.")),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{added}");

    let (status, classified) = scene.classify(json!({"index": 0})).await;

    assert_eq!(status, StatusCode::OK, "{classified}");
    assert_eq!(classified["label"], "anger");
    let sent = scene.fake.bodies();
    let prompt = sent.first().expect("one request").to_string();
    assert!(
        !prompt.contains("What a day."),
        "the chat was read as if it ended at the message asked about: {prompt}"
    );
    assert_eq!(
        messages(&scene.fixture, &scene.chat),
        2,
        "the chat is as it was"
    );
}

#[tokio::test]
async fn a_classification_leaves_a_reply_under_way_alone() {
    let texts: Vec<String> = (0..400).map(|index| format!("w{index} ")).collect();
    let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
    let long = Answer::Stream {
        pieces: reply(&texts, 0),
        pause: Duration::from_millis(20),
    };
    let scene = Scene::answering("expressions-aside", vec![long, quick("joy")]).await;
    scene.settings(json!({"api": 2})).await;
    let revision = scene.revision().await;
    let replying = scene
        .app
        .clone()
        .oneshot(posted(
            &route(BEA, &scene.chat, "/reply"),
            &json!({"revision": revision, "text": "Hello.", "model": "openai/gpt-4o-mini"}),
        ))
        .await
        .unwrap();
    assert_eq!(replying.status(), StatusCode::OK);
    while scene.fake.bodies().is_empty() {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    let began = Instant::now();
    let (status, classified) = scene.classify(json!({})).await;

    assert_eq!(status, StatusCode::OK, "{classified}");
    assert_eq!(classified["label"], "joy");
    assert!(
        began.elapsed() < Duration::from_secs(4),
        "the classification waited for the reply's slot: {:?}",
        began.elapsed()
    );
    drop(replying);
}

#[tokio::test]
async fn a_sprite_the_browser_holds_answers_not_modified() {
    let scene = Scene::new("expressions-etag", vec![]).await;
    let (status, _) = scene.upload("joy", ImageFormat::Png).await;
    assert_eq!(status, StatusCode::OK);
    let path = format!("/api/characters/{BEA}/sprites/joy");
    let asked = |uri: String, tag: Option<String>| {
        let mut request = Request::builder().uri(uri);
        if let Some(tag) = tag {
            request = request.header(header::IF_NONE_MATCH, tag);
        }
        scene
            .app
            .clone()
            .oneshot(request.body(Body::empty()).unwrap())
    };

    let first = asked(path.clone(), None).await.unwrap();
    assert_eq!(first.status(), StatusCode::OK);
    assert_eq!(first.headers()[header::CACHE_CONTROL], "private, no-cache");
    let tag = first.headers()[header::ETAG].to_str().unwrap().to_owned();
    let again = asked(format!("{path}?v=1"), Some(tag)).await.unwrap();

    assert_eq!(again.status(), StatusCode::NOT_MODIFIED);
    assert_eq!(
        again.headers()[header::CACHE_CONTROL],
        "private, max-age=31536000, immutable"
    );
}
