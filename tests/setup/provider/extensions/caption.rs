use axum::Router;
use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::chats::messages::attachments::{pixel, upload};
use crate::chats::reply::fake::{Answer, Fake};
use crate::chats::reply::quick;
use crate::chats::{BEA, bea};
use crate::{Fixture, ask, get, put};

/// The model the captioning settings name.
const MODEL: &str = "openai/gpt-4o-mini";

/// The model list, naming [`MODEL`] as taking `inputs`.
fn catalog(inputs: &[&str]) -> Answer {
    let body = json!({"data": [{
        "id": MODEL,
        "name": "GPT-4o mini",
        "context_length": 128_000,
        "pricing": {"prompt": "0", "completion": "0"},
        "architecture": {"input_modalities": inputs},
    }]});
    Answer::Body(200, body.to_string())
}

/// A fixture with the [`BEA`] card, an app that asks `fake` for captions with
/// a key set, and the captioning model picked.
struct Scene {
    fixture: Fixture,
    fake: Fake,
    app: Router,
}

impl Scene {
    async fn new(label: &str, answers: Vec<Answer>) -> Self {
        let fixture = Fixture::new(label);
        bea(&fixture);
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
        let (status, settings) = put(
            app.clone(),
            "/api/caption/settings",
            json!({"multimodal_model": MODEL}),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{settings}");
        Self { fixture, fake, app }
    }

    /// Uploads a one-pixel picture and answers its URL.
    async fn picture(&self) -> String {
        upload(&self.fixture, "/api/user/images/Bea", &pixel()).await["url"]
            .as_str()
            .expect("an uploaded picture has a URL")
            .to_owned()
    }

    async fn caption(&self, asked: Value) -> (StatusCode, Value) {
        ask(self.app.clone(), "POST", "/api/caption", Some(asked)).await
    }

    /// The one message of the last request the fake was sent.
    fn sent(&self) -> Value {
        let bodies = self.fake.bodies();
        let last = bodies.last().expect("the fake was asked for a caption");
        last["messages"]
            .as_array()
            .expect("a request carries messages")
            .last()
            .expect("a request carries one message")
            .clone()
    }
}

#[tokio::test]
async fn settings_read_at_their_defaults() {
    let fixture = Fixture::new("caption-settings-defaults");

    let (status, settings) = get(fixture.app(), "/api/caption/settings").await;

    assert_eq!(status, StatusCode::OK, "{settings}");
    assert_eq!(settings["source"], "multimodal");
    assert_eq!(settings["multimodal_api"], "openrouter");
    assert_eq!(settings["multimodal_model"], "");
    assert_eq!(settings["prompt"], "What's in this image?");
    assert_eq!(
        settings["template"],
        "[{{user}} sends {{char}} a picture that contains: {{caption}}]"
    );
    assert_eq!(settings["auto_mode"], false);
    assert_eq!(settings["refine_mode"], false);
}

#[tokio::test]
async fn a_change_keeps_the_settings_it_does_not_name() {
    let fixture = Fixture::new("caption-settings-change");

    let (status, settings) = put(
        fixture.app(),
        "/api/caption/settings",
        json!({"multimodal_model": "google/gemini-2.5-flash", "auto_mode": true}),
    )
    .await;

    assert_eq!(status, StatusCode::OK, "{settings}");
    assert_eq!(settings["multimodal_model"], "google/gemini-2.5-flash");
    assert_eq!(settings["auto_mode"], true);
    assert_eq!(settings["prompt"], "What's in this image?");
    let (status, read) = get(fixture.app(), "/api/caption/settings").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(read, settings);
    assert_eq!(
        fixture.settings()["extension_settings"]["caption"]["multimodal_model"],
        "google/gemini-2.5-flash",
        "the change goes where SillyTavern keeps it"
    );
}

#[tokio::test]
async fn a_setting_taverne_does_not_know_is_turned_down() {
    let fixture = Fixture::new("caption-settings-unknown");

    let (status, failure) = put(
        fixture.app(),
        "/api/caption/settings",
        json!({"nonesuch": 1}),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST, "{failure}");
    assert_eq!(failure["error"]["code"], "bad_request");
}

#[tokio::test]
async fn the_request_carries_the_picture_as_an_image_part_and_the_prompt() {
    let scene = Scene::new(
        "caption-sends",
        vec![
            catalog(&["text", "image"]),
            quick(&["A single ", "pixel."], 0),
        ],
    )
    .await;
    let url = scene.picture().await;

    let (status, answered) = scene.caption(json!({"url": url, "card": BEA})).await;

    assert_eq!(status, StatusCode::OK, "{answered}");
    let sent = scene.sent();
    assert_eq!(sent["role"], "user");
    let parts = sent["content"]
        .as_array()
        .expect("the message carries parts, not plain text");
    assert_eq!(
        parts[0],
        json!({"type": "text", "text": "What's in this image?"})
    );
    assert_eq!(parts[1]["type"], "image_url");
    let data = parts[1]["image_url"]["url"]
        .as_str()
        .expect("the picture goes as a data URL");
    assert!(
        data.starts_with("data:image/png;base64,iVBORw0KGgo"),
        "{data}"
    );
    assert_eq!(answered["caption"], "A single pixel.");
    assert_eq!(
        answered["text"], "[Ada Lovelace sends Bea a picture that contains: A single pixel.]",
        "the template is filled in, macros and all"
    );
}

#[tokio::test]
async fn the_prompt_the_caller_sends_stands_in_for_the_settings_one() {
    let scene = Scene::new(
        "caption-own-prompt",
        vec![catalog(&["text", "image"]), quick(&["A door."], 0)],
    )
    .await;
    let url = scene.picture().await;

    let (status, answered) = scene
        .caption(json!({"url": url, "card": BEA, "prompt": "What does {{char}} see?"}))
        .await;

    assert_eq!(status, StatusCode::OK, "{answered}");
    assert_eq!(
        scene.sent()["content"][0]["text"],
        "What does Bea see?",
        "the prompt's macros are resolved too"
    );
}

#[tokio::test]
async fn a_model_that_takes_no_picture_is_turned_down_with_the_reason() {
    let scene = Scene::new("caption-blind", vec![catalog(&["text"])]).await;
    let url = scene.picture().await;

    let (status, failure) = scene.caption(json!({"url": url, "card": BEA})).await;

    assert_eq!(status, StatusCode::BAD_REQUEST, "{failure}");
    assert_eq!(failure["error"]["code"], "bad_request");
    let message = failure["error"]["message"]
        .as_str()
        .expect("a failure carries a message");
    assert!(
        message.contains(MODEL) && message.contains("image"),
        "{message}"
    );
}

#[tokio::test]
async fn a_url_outside_the_attachment_store_is_turned_down() {
    let scene = Scene::new("caption-outside", Vec::new()).await;

    for url in [
        "/user/images/Bea/../../../settings.json",
        "/characters/Bea.png",
        "/etc/passwd",
    ] {
        let (status, failure) = scene.caption(json!({"url": url})).await;

        assert_eq!(status, StatusCode::BAD_REQUEST, "{url}: {failure}");
        assert_eq!(failure["error"]["code"], "bad_request", "{url}");
    }
}

#[tokio::test]
async fn a_picture_this_server_does_not_keep_is_turned_down() {
    let scene = Scene::new("caption-missing", Vec::new()).await;

    let (status, failure) = scene
        .caption(json!({"url": "/user/images/Bea/1764000000000.png"}))
        .await;

    assert_eq!(status, StatusCode::NOT_FOUND, "{failure}");
    assert_eq!(failure["error"]["code"], "not_found");
}

#[tokio::test]
async fn a_file_that_is_no_picture_is_turned_down() {
    let scene = Scene::new("caption-not-a-picture", Vec::new()).await;
    let entry = upload(
        &scene.fixture,
        "/api/user/files?name=notes.txt",
        b"The sword was forged in a storm.",
    )
    .await;

    let (status, failure) = scene.caption(json!({"url": entry["url"]})).await;

    assert_eq!(status, StatusCode::BAD_REQUEST, "{failure}");
    let message = failure["error"]["message"].as_str().unwrap_or_default();
    assert!(message.contains("no picture"), "{message}");
}

#[tokio::test]
async fn no_model_set_is_turned_down_before_anything_is_uploaded() {
    let fixture = Fixture::new("caption-no-model");

    let (status, failure) = ask(
        fixture.app(),
        "POST",
        "/api/caption",
        Some(json!({"url": "/user/images/Bea/1.png"})),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST, "{failure}");
    let message = failure["error"]["message"].as_str().unwrap_or_default();
    assert!(message.contains("captioning model"), "{message}");
}
