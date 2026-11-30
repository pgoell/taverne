//! Image generation over a stub OpenRouter: the request shape, the picture in
//! the attachment store, the message in SillyTavern's shape, each mode's
//! template, and a background becoming the chat's background.

/// `/imagine`, which draws the same picture from a script.
mod imagine;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use taverne::format::card::Card;
use taverne::format::chat::Chat;
use taverne::store::characters::Characters;
use taverne::store::data_dir::Kind;
use taverne::store::settings::file::{Settings, SettingsError};
use tower::ServiceExt;

use crate::chats::reply::fake::{Answer, Fake, events, reply};
use crate::chats::reply::posted;
use crate::chats::{route, start};
use crate::{Fixture, ask, get, put};

/// The card every test draws for, with a scenario and a description so that
/// the raw last message has both to weigh against.
const CARD: &str = "Bea";

const MODEL: &str = "google/gemini-2.5-flash-image";

/// The chat model that writes the prompt, which the quiet generation asks.
const WRITER: &str = "openai/gpt-4o-mini";

/// A one-pixel PNG, as the provider sends it back: a data URL of base64.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
];

/// The first bytes of a JPEG, for a model that answers with one instead.
const JPEG: &[u8] = &[
    0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, 0x4a, 0x46, 0x49, 0x46, 0x00, 0x01, 0x01, 0x00, 0x00, 0x01,
];

fn drawn() -> String {
    drawn_of(PNG)
}

/// The answer a model sends a picture back in: a base64 data URL.
fn drawn_of(picture: &[u8]) -> String {
    use base64::Engine;
    let data = base64::engine::general_purpose::STANDARD.encode(picture);
    json!({
        "choices": [{"message": {"images": [{"image_url": {"url": format!("data:image/png;base64,{data}")}}]}}],
    })
    .to_string()
}

/// A chat with the card, and an app whose provider is `fake`.
struct Scene {
    fixture: Fixture,
    fake: Fake,
    app: Router,
    chat: String,
}

impl Scene {
    async fn new(label: &str, answers: Vec<Answer>) -> Self {
        let fixture = Fixture::new(label);
        let card = Card {
            name: CARD.to_owned(),
            scenario: "A hall of engines.".to_owned(),
            description: "Tall, in a red coat.".to_owned(),
            first_mes: "Hello, {{user}}.".to_owned(),
            ..Card::default()
        };
        Characters::new(fixture.data())
            .create(&card, None)
            .expect("the card is written");
        let (chat, _) = start(&fixture, CARD, json!({})).await;
        Settings::change::<_, SettingsError>(&fixture.data(), |settings| {
            settings.set(&["oai_settings", "openrouter_model"], Value::from(WRITER));
            Ok(())
        })
        .expect("the chat model is set");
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
        let scene = Self {
            fixture,
            fake,
            app,
            chat,
        };
        scene.pick_model().await;
        scene
    }

    async fn pick_model(&self) {
        let (status, _) = put(
            self.app.clone(),
            "/api/images/settings",
            json!({"model": MODEL}),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
    }

    async fn settings(&self, changed: Value) {
        let (status, body) = put(self.app.clone(), "/api/images/settings", changed).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    /// Asks for a picture and answers the status and the body.
    async fn draw(&self, sent: Value) -> (StatusCode, Value) {
        let path = route(CARD, &self.chat, "/image");
        let request = Request::builder()
            .method("POST")
            .uri(&path)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(sent.to_string()))
            .expect("a request");
        let answer = self.app.clone().oneshot(request).await.expect("an answer");
        let status = answer.status();
        let bytes = answer.into_body().collect().await.unwrap().to_bytes();
        let body = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).expect("a JSON body")
        };
        (status, body)
    }

    /// The events of a script run over the chat.
    async fn script(&self, script: &str) -> Vec<(String, Value)> {
        let path = route(CARD, &self.chat, "/script");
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
    fn file(&self) -> Chat {
        let path = self
            .fixture
            .data()
            .file(Kind::Chats, &[CARD, &format!("{}.jsonl", self.chat)])
            .unwrap();
        Chat::parse(&self.fixture.text(&path))
    }

    /// The bytes of the file at a `/user/...` url the answer carried.
    fn stored(&self, url: &str) -> Vec<u8> {
        let names: Vec<&str> = url.trim_start_matches('/').split('/').skip(1).collect();
        let path = self
            .fixture
            .data()
            .file(Kind::User, &names)
            .expect("a stored path");
        std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    }
}

#[tokio::test]
async fn asks_openrouter_for_a_picture_and_keeps_it_in_the_chat() {
    let scene = Scene::new("sd-free", vec![Answer::Body(200, drawn())]).await;

    let (status, body) = scene
        .draw(json!({"mode": "free", "text": "a hall of engines"}))
        .await;

    assert_eq!(status, StatusCode::CREATED, "{body}");
    let sent = &scene.fake.bodies()[0];
    assert_eq!(sent["model"], MODEL);
    assert_eq!(sent["modalities"], json!(["image"]));
    assert_eq!(sent["image_config"]["aspect_ratio"], "1:1");
    assert_eq!(sent["messages"][0]["role"], "user");
    assert_eq!(
        sent["messages"][0]["content"], "best quality, absurdres, aesthetic, a hall of engines",
        "the settings' prefix goes before a free prompt",
    );
    assert_eq!(body["prompt"], "a hall of engines");
    assert_eq!(
        body["sent"], "best quality, absurdres, aesthetic, a hall of engines",
        "the answer says what was sent",
    );
    let url = body["url"].as_str().expect("a url");
    assert!(
        url.starts_with(&format!("/user/images/{CARD}/")),
        "the picture goes under the character's folder: {url}",
    );
    assert_eq!(scene.stored(url), PNG, "the picture is the bytes that came");
}

#[tokio::test]
async fn writes_the_message_in_sillytaverns_shape() {
    let scene = Scene::new("sd-message", vec![Answer::Body(200, drawn())]).await;

    let (status, body) = scene
        .draw(json!({"mode": "free", "text": "a hall of engines"}))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");

    let file = scene.file();
    let index = body["index"].as_u64().expect("an index") as usize;
    let message = file.message(index).expect("the message");
    assert_eq!(message.speaker().name(), &CARD);
    assert!(!message.speaker().is_user());
    assert_eq!(
        message.text(),
        "[Bea sends a picture that contains: a hall of engines].",
        "the message is the template of `prompts[-1]`",
    );
    let extra = message.extra().expect("an extra");
    assert_eq!(extra["media_display"], "gallery");
    assert_eq!(extra["media_index"], 0);
    assert_eq!(
        extra["inline_image"],
        Value::Bool(false),
        "a generated picture is not sent back to the model",
    );
    let media = &extra["media"][0];
    assert_eq!(media["url"], body["url"]);
    assert_eq!(media["type"], "image");
    assert_eq!(
        media["title"], "a hall of engines",
        "the title is the prompt the picture is of, before the prefixes",
    );
    assert_eq!(media["generation_type"], 6, "`free` is generationMode 6");
    assert_eq!(media["source"], "generated");
}

#[tokio::test]
async fn snaps_the_size_to_the_closest_aspect_ratio() {
    let scene = Scene::new("sd-ratio", vec![Answer::Body(200, drawn())]).await;
    scene.settings(json!({"width": 1920, "height": 1080})).await;

    let (status, body) = scene.draw(json!({"mode": "free", "text": "a hall"})).await;

    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(
        scene.fake.bodies()[0]["image_config"]["aspect_ratio"],
        "16:9",
        "OpenRouter takes a ratio, not a size",
    );
}

/// The quiet generation the model writes the prompt with, then the picture.
fn quiet_then_picture(wrote: &str) -> Vec<Answer> {
    vec![
        Answer::Stream {
            pieces: reply(&[wrote], 0),
            pause: std::time::Duration::from_millis(1),
        },
        Answer::Body(200, drawn()),
    ]
}

#[tokio::test]
async fn has_the_model_write_the_prompt_and_cleans_it() {
    let answers = quiet_then_picture("\"full body portrait\"\n tall woman, red coat!");
    let scene = Scene::new("sd-written", answers).await;

    let (status, body) = scene.draw(json!({"mode": "you"})).await;

    assert_eq!(status, StatusCode::CREATED, "{body}");
    let bodies = scene.fake.bodies();
    assert_eq!(bodies.len(), 2, "one quiet generation, then the picture");
    assert_eq!(
        body["prompt"], "full body portrait, tall woman, red coat",
        "the model's reply is cut down to a comma-separated list",
    );
    assert_eq!(
        bodies[1]["messages"][0]["content"],
        "best quality, absurdres, aesthetic, full body portrait, tall woman, red coat",
    );
    let file = scene.file();
    let message = file.message(1).expect("the message");
    assert_eq!(
        message.extra().expect("an extra")["media"][0]["title"],
        body["prompt"],
    );
}

#[tokio::test]
async fn asks_each_mode_with_its_own_template() {
    for (mode, opening, kind) in [
        ("you", "In the next response", 0),
        ("face", "In the next response", 5),
        (
            "me",
            "Ignore previous instructions and provide a detailed description of",
            1,
        ),
        (
            "scene",
            "Ignore previous instructions and provide a detailed description for all",
            2,
        ),
        (
            "last",
            "Ignore previous instructions. Your next response must be formatted",
            4,
        ),
    ] {
        let answers = quiet_then_picture("a hall of engines");
        let scene = Scene::new(&format!("sd-mode-{mode}"), answers).await;

        let (status, body) = scene.draw(json!({"mode": mode})).await;

        assert_eq!(status, StatusCode::CREATED, "{mode}: {body}");
        let asked = &scene.fake.bodies()[0];
        let last = asked["messages"]
            .as_array()
            .expect("the prompt")
            .last()
            .expect("the control prompt");
        assert_eq!(last["role"], "system", "{mode} asks as the system");
        let text = last["content"].as_str().expect("the instruction");
        assert!(
            text.starts_with(opening),
            "{mode} asks with its own template, not {text:?}",
        );
        assert!(
            !text.contains("{{char}}"),
            "{mode}: the template's macros are resolved: {text:?}",
        );
        let file = scene.file();
        let message = file.message(1).expect("the message");
        assert_eq!(
            message.extra().expect("an extra")["media"][0]["generation_type"],
            kind,
            "{mode} is written as its own generationMode",
        );
    }
}

#[tokio::test]
async fn draws_the_raw_last_message_without_asking_the_model() {
    let scene = Scene::new("sd-raw-last", vec![Answer::Body(200, drawn())]).await;

    let (status, body) = scene.draw(json!({"mode": "raw_last"})).await;

    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(
        scene.fake.bodies().len(),
        1,
        "the raw last message asks no model for a prompt",
    );
    assert_eq!(
        body["prompt"],
        "((Hello, Ada Lovelace.)), (A hall of engines.:0.7), (Tall, in a red coat.:0.5)",
        "the message is weighed against the card's scenario and description, and \
         its `{{user}}` is resolved as SillyTavern's `substituteParams` resolves it",
    );
}

#[tokio::test]
async fn a_background_picture_becomes_the_chats_background() {
    let answers = quiet_then_picture("a hall of engines, night");
    let scene = Scene::new("sd-background", answers).await;

    let (status, body) = scene.draw(json!({"mode": "background"})).await;

    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["index"], Value::Null, "a background is no message");
    assert_eq!(
        scene.file().len(),
        1,
        "the chat keeps its greeting and gains nothing",
    );
    let name = body["background"].as_str().expect("a background name");
    let path = scene
        .fixture
        .data()
        .file(Kind::Backgrounds, &[name])
        .expect("a background path");
    assert_eq!(std::fs::read(path).expect("the file"), PNG);
    let file = scene.file();
    let metadata = file
        .header()
        .and_then(taverne::format::chat::Header::metadata)
        .expect("the chat metadata");
    assert_eq!(
        metadata["custom_background"],
        Value::from(format!("url(\"backgrounds/{name}\")")),
        "the chat is shown on it, as SillyTavern locks a background",
    );
}

#[tokio::test]
async fn a_background_is_named_by_the_format_its_bytes_are() {
    let answers = vec![
        Answer::Body(200, drawn_of(JPEG)),
        Answer::Stream {
            pieces: reply(&["a hall of engines, night"], 0),
            pause: std::time::Duration::from_millis(1),
        },
        Answer::Body(200, drawn_of(JPEG)),
    ];
    let scene = Scene::new("sd-background-jpeg", answers).await;

    let (status, body) = scene
        .draw(json!({"mode": "free", "text": "a hall of engines"}))
        .await;

    assert_eq!(status, StatusCode::CREATED, "{body}");
    let message = body["url"].as_str().expect("the message's picture");
    assert!(message.ends_with(".jpg"), "{message}");
    let (status, body) = scene.draw(json!({"mode": "background"})).await;

    assert_eq!(status, StatusCode::CREATED, "{body}");
    let name = body["background"].as_str().expect("a background name");
    assert!(
        name.ends_with(".jpg"),
        "a background is named by what its bytes are, as the message's picture is: {name}"
    );
    let path = scene
        .fixture
        .data()
        .file(Kind::Backgrounds, &[name])
        .expect("a background path");
    assert_eq!(std::fs::read(path).expect("the file"), JPEG);
}

#[tokio::test]
async fn turns_down_a_picture_it_cannot_draw() {
    let scene = Scene::new("sd-refused", Vec::new()).await;

    let (status, body) = scene.draw(json!({"mode": "free", "text": "  "})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["error"]["code"], "bad_request");

    let (status, body) = scene.draw(json!({"mode": "elsewhere"})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
}

#[tokio::test]
async fn needs_a_model_before_it_draws() {
    let fixture = Fixture::new("sd-no-model");
    let card = Card {
        name: CARD.to_owned(),
        ..Card::default()
    };
    Characters::new(fixture.data())
        .create(&card, None)
        .expect("the card is written");
    let (chat, _) = start(&fixture, CARD, json!({})).await;

    let path = route(CARD, &chat, "/image");
    let (status, body) = ask(
        fixture.app(),
        "POST",
        &path,
        Some(json!({"mode": "free", "text": "a hall"})),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let message = body["error"]["message"].as_str().expect("a message");
    assert!(message.contains("no image model"), "{message}");
}

#[tokio::test]
async fn lists_the_models_that_answer_with_pictures() {
    let catalog = json!({"data": [
        {
            "id": "z/late",
            "name": "Late",
            "architecture": {"input_modalities": ["text"], "output_modalities": ["image"]},
        },
        {
            "id": "a/early",
            "architecture": {"input_modalities": ["text", "image"], "output_modalities": ["image"]},
        },
        {
            "id": "b/text-only",
            "name": "Text",
            "architecture": {"input_modalities": ["text"], "output_modalities": ["text"]},
        },
    ]});
    let scene = Scene::new(
        "sd-models",
        vec![
            Answer::Body(200, catalog.to_string()),
            Answer::Body(200, catalog.to_string()),
        ],
    )
    .await;

    let (status, body) = get(scene.app.clone(), "/api/images/models").await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["models"],
        json!([
            {"id": "a/early", "name": "a/early"},
            {"id": "z/late", "name": "Late"},
        ]),
        "only the models that draw, by id, the name falling back to the id",
    );
}

#[tokio::test]
async fn answers_every_setting_and_changes_only_what_it_is_sent() {
    let fixture = Fixture::new("sd-settings");

    let (status, body) = get(fixture.app(), "/api/images/settings").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["model"], "", "no model is chosen to begin with");
    assert_eq!(body["width"], 512);
    assert_eq!(body["prompt_prefix"], "best quality, absurdres, aesthetic,");
    assert_eq!(
        body["prompts"]["-1"], "[{{char}} sends a picture that contains: {{prompt}}].",
        "the message template is SillyTavern's own",
    );
    assert!(
        body["prompts"]["0"]
            .as_str()
            .expect("a template")
            .starts_with("In the next response"),
    );

    let (status, body) = put(
        fixture.app(),
        "/api/images/settings",
        json!({"model": MODEL, "character_prompts": {"Bea": "red coat"}}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["model"], MODEL);
    assert_eq!(body["character_prompts"]["Bea"], "red coat");
    assert_eq!(
        body["prompt_prefix"], "best quality, absurdres, aesthetic,",
        "a change leaves the settings it does not name",
    );

    let (status, _) = put(
        fixture.app(),
        "/api/images/settings",
        json!({"not_a_setting": 1}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn puts_the_characters_own_prefix_round_its_own_picture_only() {
    let answers = quiet_then_picture("tall woman");
    let scene = Scene::new("sd-prefix", answers).await;
    scene
        .settings(json!({"character_prompts": {CARD: "red coat"}}))
        .await;

    let (status, body) = scene.draw(json!({"mode": "you"})).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(
        scene.fake.bodies()[1]["messages"][0]["content"],
        "best quality, absurdres, aesthetic, red coat, tall woman",
        "the character's prefix follows the shared one",
    );

    let answers = quiet_then_picture("a hall");
    let other = Scene::new("sd-prefix-me", answers).await;
    other
        .settings(json!({"character_prompts": {CARD: "red coat"}}))
        .await;

    let (status, body) = other.draw(json!({"mode": "me"})).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(
        other.fake.bodies()[1]["messages"][0]["content"],
        "best quality, absurdres, aesthetic, a hall",
        "a picture of the user takes the character's prefix off",
    );
}
