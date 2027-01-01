use serde_json::{Value, json};
use taverne::store::data_dir::Kind;

use super::fake::Answer;
use super::options::caching::post_process;
use super::{MODEL, Scene, done, quick};
use crate::chats::messages::attachments::{pixel, upload};

/// The user message a vision model is sent for a picture, with the preset's
/// `inline_image_quality` at `low`.
const VISION: &str = include_str!("golden/vision.json");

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

/// Turns the preset's picture inlining on or off.
fn inline_images(scene: &Scene, on: bool) {
    let path = scene
        .fixture
        .data()
        .file(Kind::OpenAiSettings, &["Default.json"])
        .unwrap();
    let mut preset: Value = serde_json::from_str(&scene.fixture.text(&path)).unwrap();
    preset["image_inlining"] = json!(on);
    preset["inline_image_quality"] = json!("low");
    std::fs::write(&path, preset.to_string()).unwrap();
}

/// Sends "What is this?" with a picture and answers the reply's events and
/// the picture's URL.
async fn send_picture(scene: &Scene, revision: String) -> (Vec<(String, Value)>, Value) {
    let image = upload(&scene.fixture, "/api/user/images/Bea", &pixel()).await;
    let events = scene
        .reply(json!({
            "revision": revision,
            "text": "What is this?",
            "model": MODEL,
            "attachments": {"media": [image]},
        }))
        .await;
    (events, image["url"].clone())
}

fn last_sent(scene: &Scene) -> Value {
    let bodies = scene.fake.bodies();
    bodies.last().unwrap()["messages"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone()
}

#[tokio::test]
async fn a_vision_model_is_sent_the_picture_after_the_text() {
    let (scene, revision) = Scene::new(
        "reply-vision",
        vec![catalog(&["text", "image"]), quick(&["A pixel."], 0)],
    )
    .await;
    inline_images(&scene, true);

    let (events, _) = send_picture(&scene, revision).await;

    assert_eq!(done(&events)["left_out"], json!([]));
    let golden: Value = serde_json::from_str(VISION).unwrap();
    assert_eq!(last_sent(&scene), golden);
}

#[tokio::test]
async fn a_model_without_vision_goes_without_the_picture_and_says_so() {
    let (scene, revision) = Scene::new(
        "reply-blind",
        vec![catalog(&["text"]), quick(&["A what?"], 0)],
    )
    .await;
    inline_images(&scene, true);

    let (events, url) = send_picture(&scene, revision).await;

    assert_eq!(
        last_sent(&scene),
        json!({"role": "user", "content": "What is this?"})
    );
    assert_eq!(
        done(&events)["left_out"],
        json!([{"message": 1, "url": url, "reason": format!("{MODEL} takes no image")}])
    );
}

#[tokio::test]
async fn a_preset_that_inlines_no_pictures_sends_none_and_asks_for_no_model_list() {
    let (scene, revision) = Scene::new("reply-no-inline", vec![quick(&["Hm."], 0)]).await;

    let (events, _) = send_picture(&scene, revision).await;

    assert_eq!(scene.fake.bodies().len(), 1);
    assert_eq!(last_sent(&scene)["content"], "What is this?");
    assert_eq!(
        done(&events)["left_out"][0]["reason"],
        "the preset sends no image: turn on its image_inlining"
    );
}

#[tokio::test]
async fn a_text_file_goes_into_the_prompt_ahead_of_its_message() {
    let (scene, revision) = Scene::new("reply-file", vec![quick(&["Tea it is."], 0)]).await;
    let file = upload(
        &scene.fixture,
        "/api/user/files?name=notes.txt",
        b"Bea likes tea.",
    )
    .await;

    let events = scene
        .reply(json!({
            "revision": revision,
            "text": "What should I bring?",
            "model": MODEL,
            "attachments": {"files": [file]},
        }))
        .await;

    assert_eq!(
        last_sent(&scene)["content"],
        "Bea likes tea.\n\nWhat should I bring?"
    );
    assert_eq!(done(&events)["left_out"], json!([]));
    assert_eq!(
        scene.texts()[1],
        "What should I bring?",
        "the chat keeps the message as written"
    );
}

/// Merging joins the system prompts, so the picture's message moves up in the
/// request; the picture still reaches it.
#[tokio::test]
async fn a_merged_prompt_sends_the_picture_with_its_message() {
    let (scene, revision) = Scene::new(
        "reply-vision-merged",
        vec![catalog(&["text", "image"]), quick(&["A pixel."], 0)],
    )
    .await;
    inline_images(&scene, true);
    post_process(&scene, "merge");

    let (events, _) = send_picture(&scene, revision).await;

    assert_eq!(done(&events)["left_out"], json!([]));
    let golden: Value = serde_json::from_str(VISION).unwrap();
    assert_eq!(last_sent(&scene), golden);
}

/// Sends a picture with no words and answers the reply's events.
async fn send_bare_picture(scene: &Scene, revision: &str) -> Vec<(String, Value)> {
    let image = upload(&scene.fixture, "/api/user/images/Bea", &pixel()).await;
    scene
        .reply(json!({
            "revision": revision,
            "text": "",
            "model": MODEL,
            "attachments": {"media": [image]},
        }))
        .await
}

#[tokio::test]
async fn a_picture_with_no_words_reaches_the_model() {
    for mode in ["", "merge", "strict"] {
        let (scene, revision) = Scene::new(
            &format!("reply-bare-picture-{mode}"),
            vec![catalog(&["text", "image"]), quick(&["A pixel."], 0)],
        )
        .await;
        inline_images(&scene, true);
        post_process(&scene, mode);

        let events = send_bare_picture(&scene, &revision).await;

        assert_eq!(done(&events)["left_out"], json!([]), "{mode}");
        let sent = last_sent(&scene);
        assert_eq!(sent["role"], "user", "{mode}: {sent}");
        let parts = sent["content"].as_array().unwrap();
        assert!(
            parts.iter().any(|part| part["type"] == "image_url"),
            "{mode}: {sent}"
        );
    }
}

#[tokio::test]
async fn a_picture_with_no_words_that_is_left_out_sends_no_empty_message() {
    let (scene, revision) = Scene::new(
        "reply-bare-picture-blind",
        vec![catalog(&["text"]), quick(&["Hm?"], 0)],
    )
    .await;
    inline_images(&scene, true);

    let events = send_bare_picture(&scene, &revision).await;

    assert_eq!(done(&events)["left_out"][0]["message"], 1);
    let bodies = scene.fake.bodies();
    let sent = bodies.last().unwrap()["messages"].as_array().unwrap();
    assert!(
        sent.iter().all(|message| message["content"] != ""),
        "{sent:?}"
    );
}
