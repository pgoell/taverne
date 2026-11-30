//! `/imagine`: the picture a script draws, and what it hands down the pipe.

use super::{PNG, Scene, drawn, quiet_then_picture};
use crate::chats::reply::fake::Answer;
use crate::chats::script::ended;

#[tokio::test]
async fn the_imagine_command_draws_and_hands_the_url_down_the_pipe() {
    let scene = Scene::new("sd-imagine", quiet_then_picture("a hall of engines")).await;

    let events = scene.script("/imagine face | /pass {{pipe}}").await;

    let url = ended(&events)["pipe"].as_str().expect("the picture's url");
    assert!(url.starts_with("/user/images/"), "{url}");
    assert_eq!(scene.stored(url), PNG, "the picture is where the url says");
    let file = scene.file();
    let message = file.message(1).expect("the message");
    assert_eq!(
        message.extra().expect("an extra")["media"][0]["generation_type"],
        5,
        "/imagine face draws the face",
    );
}

#[tokio::test]
async fn the_imagine_command_reads_anything_but_a_trigger_word_as_the_prompt() {
    let scene = Scene::new("sd-imagine-free", vec![Answer::Body(200, drawn())]).await;

    let events = scene.script("/imagine a lighthouse at dusk").await;

    assert!(
        ended(&events)["pipe"]
            .as_str()
            .is_some_and(|url| url.starts_with("/user/images/")),
        "{events:?}",
    );
    assert_eq!(
        scene.fake.bodies()[0]["messages"][0]["content"],
        "best quality, absurdres, aesthetic, a lighthouse at dusk",
        "the whole text is the prompt, with no model asked to write one",
    );
}

#[tokio::test]
async fn a_free_prompt_with_wide_letters_is_drawn() {
    let scene = Scene::new("sd-imagine-wide", vec![Answer::Body(200, drawn())]).await;

    let events = scene.script("/imagine 猫と犬").await;

    assert!(
        ended(&events)["pipe"]
            .as_str()
            .is_some_and(|url| url.starts_with("/user/images/")),
        "{events:?}",
    );
    assert_eq!(
        scene.fake.bodies()[0]["messages"][0]["content"],
        "best quality, absurdres, aesthetic, 猫と犬",
    );
}
