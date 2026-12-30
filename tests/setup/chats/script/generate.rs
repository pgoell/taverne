use std::time::Duration;

use serde_json::{Value, json};

use super::super::reply::fake::{Answer, reply};
use super::{Scene, ended};

/// A streamed answer whose pieces arrive as fast as the fake can write them.
fn quick(texts: &[&str]) -> Answer {
    Answer::Stream {
        pieces: reply(texts, 0),
        pause: Duration::from_millis(2),
    }
}

/// A streamed answer whose pieces arrive far enough apart that a run can act
/// between two of them.
fn slow(texts: &[&str]) -> Answer {
    Answer::Stream {
        pieces: reply(texts, 0),
        pause: Duration::from_millis(150),
    }
}

/// The greeting the fixture's chat starts on.
const GREETING: &str = "Hello, Ada Lovelace.";

#[tokio::test]
async fn gen_hands_the_answer_down_the_pipe_and_leaves_the_chat_alone() {
    let scene = Scene::asking("script-gen", vec![quick(&["A lamp", " and a chair."])]).await;

    let events = scene.run("/gen Describe the room | /pass").await;

    assert_eq!(ended(&events)["pipe"], "A lamp and a chair.");
    assert_eq!(scene.texts(), [GREETING], "the chat keeps none of it");
}

#[tokio::test]
async fn gen_asks_with_the_chat_as_context_and_the_prompt_last() {
    let scene = Scene::asking("script-gen-prompt", vec![quick(&["Yes."])]).await;

    let events = scene.run("/gen Describe the room").await;

    assert_eq!(ended(&events)["pipe"], "Yes.");
    let fake = scene.fake.as_ref().expect("a fake");
    let messages = fake.bodies()[0]["messages"]
        .as_array()
        .expect("messages")
        .clone();
    let last = messages.last().expect("a last message");
    assert_eq!(last["role"], "system");
    assert_eq!(last["content"], "Describe the room");
    let said: Vec<&str> = messages
        .iter()
        .filter_map(|message| message["content"].as_str())
        .collect();
    assert!(
        said.iter().any(|content| content.contains(GREETING)),
        "the chat is the context: {said:?}"
    );
}

#[tokio::test]
async fn gen_cuts_the_answer_back_to_its_last_sentence_when_asked() {
    let scene = Scene::asking(
        "script-gen-trim",
        vec![quick(&["One whole thought. And half a"])],
    )
    .await;

    let events = scene.run("/gen trim=true Say something").await;

    assert_eq!(ended(&events)["pipe"], "One whole thought.");
}

#[tokio::test]
async fn gen_takes_the_reply_length_the_call_names() {
    let scene = Scene::asking("script-gen-length", vec![quick(&["Short."])]).await;

    let events = scene.run("/gen length=64 Say something").await;

    assert_eq!(ended(&events)["pipe"], "Short.");
    let fake = scene.fake.as_ref().expect("a fake");
    assert_eq!(fake.bodies()[0]["max_tokens"], 64);
}

#[tokio::test]
async fn genraw_asks_with_the_prompt_alone_and_no_chat_behind_it() {
    let scene = Scene::asking("script-genraw", vec![quick(&["Because of Rayleigh."])]).await;

    let events = scene
        .run("/genraw system=\"You are terse\" Why is the sky blue?")
        .await;

    assert_eq!(ended(&events)["pipe"], "Because of Rayleigh.");
    let fake = scene.fake.as_ref().expect("a fake");
    let messages = fake.bodies()[0]["messages"]
        .as_array()
        .expect("messages")
        .clone();
    assert_eq!(messages.len(), 2, "{messages:?}");
    assert_eq!(messages[0]["role"], "system");
    assert_eq!(messages[0]["content"], "You are terse");
    assert_eq!(messages[1]["role"], "user");
    assert_eq!(messages[1]["content"], "Why is the sky blue?");
    assert_eq!(scene.texts(), [GREETING]);
}

#[tokio::test]
async fn genraw_drops_the_name_the_model_opened_with() {
    let scene = Scene::asking("script-genraw-trim", vec![quick(&["Bea: Hello there."])]).await;

    let events = scene.run("/genraw Say hello").await;

    assert_eq!(ended(&events)["pipe"], "Hello there.");
}

#[tokio::test]
async fn trigger_puts_the_reply_in_the_chat_before_the_next_command_runs() {
    let scene = Scene::asking(
        "script-trigger-await",
        vec![slow(&["I am ", "right ", "here."])],
    )
    .await;

    let events = scene.run("/trigger await=true | /pass done").await;

    assert_eq!(ended(&events)["pipe"], "done");
    assert_eq!(
        scene.texts(),
        [GREETING, "I am right here."],
        "the reply is in the chat by the time /pass runs"
    );
}

#[tokio::test]
async fn trigger_without_await_leaves_the_reply_to_arrive_on_its_own() {
    let scene = Scene::asking("script-trigger", vec![quick(&["On my way."])]).await;

    let events = scene.run("/trigger | /pass done").await;

    assert_eq!(ended(&events)["pipe"], "done");
    assert_eq!(scene.settled(2).await, [GREETING, "On my way."]);
}

#[tokio::test]
async fn stop_ends_the_generation_under_way_and_keeps_what_arrived() {
    let scene = Scene::asking(
        "script-stop",
        vec![slow(&["Half ", "a ", "thought ", "and ", "more."])],
    )
    .await;

    let events = scene.run("/trigger | /delay 250 | /stop").await;

    assert_eq!(
        ended(&events)["pipe"],
        "true",
        "a generation was under way: {events:?}"
    );
    let kept = scene.settled(2).await;
    let partial = kept.get(1).expect("the reply is in the chat").clone();
    assert!(!partial.is_empty(), "what arrived is kept");
    assert!(
        "Half a thought and more.".starts_with(&partial) && partial != "Half a thought and more.",
        "the generation was stopped partway: {partial:?}"
    );
}

#[tokio::test]
async fn stop_answers_false_when_no_generation_is_under_way() {
    let scene = Scene::new("script-stop-idle").await;

    let events = scene.run("/stop").await;

    assert_eq!(ended(&events)["pipe"], "false");
}

#[tokio::test]
async fn sysgen_puts_the_answer_in_the_chat_as_the_narrators_message() {
    let scene = Scene::asking("script-sysgen", vec![quick(&["The hall falls quiet."])]).await;

    let events = scene.run("/sysgen Describe the hall").await;

    assert_eq!(
        ended(&events)["pipe"],
        "",
        "SillyTavern's /sysgen hands on nothing"
    );
    assert_eq!(scene.texts(), [GREETING, "The hall falls quiet."]);
    let message = scene.file().lines()[1].clone();
    assert_eq!(message["name"], "System");
    assert_eq!(message["is_user"], false);
    assert_eq!(message["extra"]["type"], "narrator");
    assert_eq!(message["force_avatar"], "img/five.png");
}

#[tokio::test]
async fn sysgen_hands_the_answer_on_when_asked_to() {
    let scene = Scene::asking("script-sysgen-pipe", vec![quick(&["Quiet."])]).await;

    let events = scene.run("/sysgen return=pipe Describe the hall").await;

    assert_eq!(ended(&events)["pipe"], "Quiet.");
}

#[tokio::test]
async fn ask_has_the_named_character_answer_in_this_chat() {
    let scene = Scene::asking("script-ask", vec![quick(&["Ada here."])]).await;

    let events = scene.run("/ask name=Ada What do you make of it?").await;

    assert_eq!(ended(&events)["pipe"], "Ada here.");
    assert_eq!(
        scene.texts(),
        [GREETING, "What do you make of it?", "Ada here."]
    );
    let answer = scene.file().lines()[2].clone();
    assert_eq!(answer["name"], "Ada");
}

#[tokio::test]
async fn ask_finds_the_character_by_the_nickname_char_becomes() {
    let scene = Scene::asking("script-ask-nickname", vec![quick(&["Mara here."])]).await;
    let characters = taverne::store::characters::Characters::new(scene.fixture.data());
    let mut card = characters.read("Bea").expect("the card").card;
    card.nickname = Some("Mara".to_owned());
    characters.edit("Bea", &card).expect("the card is written");

    let events = scene.run("/ask name={{char}} Who are you?").await;

    assert_eq!(ended(&events)["pipe"], "Mara here.", "{events:?}");
    let answer = scene.file().lines()[2].clone();
    assert_eq!(answer["name"], "Mara");
}

#[tokio::test]
async fn ask_refuses_a_name_the_characters_folder_does_not_hold() {
    let scene = Scene::new("script-ask-unknown").await;

    let events = scene.run("/ask name=Nobody Hello?").await;

    let ended = ended(&events);
    assert_eq!(events.last().expect("an event").0, "error");
    assert_eq!(ended["command"], "ask");
}

#[tokio::test]
async fn continue_refuses_a_prompt_it_cannot_put_in_the_prompt_yet() {
    let scene = Scene::new("script-continue-nudge").await;

    let events = scene.run("/continue tell me more").await;

    assert_eq!(events.last().expect("an event").0, "error");
    assert_eq!(ended(&events)["command"], "continue");
}

#[tokio::test]
async fn continue_adds_to_the_chats_last_message() {
    let scene = Scene::asking("script-continue", vec![slow(&["And", " then."])]).await;

    let events = scene.run("/continue await=true | /pass done").await;

    assert_eq!(ended(&events)["pipe"], "done");
    assert_eq!(scene.texts(), ["Hello, Ada Lovelace. And then."]);
}

#[tokio::test]
async fn regenerate_replaces_the_chats_last_reply() {
    let scene = Scene::asking("script-regenerate", vec![slow(&["Hello again."])]).await;

    let events = scene.run("/regenerate await=true | /pass done").await;

    assert_eq!(ended(&events)["pipe"], "done");
    assert_eq!(scene.texts(), ["Hello again."]);
}

#[tokio::test]
async fn impersonate_sends_the_users_next_message_as_the_runs_output() {
    let scene = Scene::asking("script-impersonate", vec![slow(&["I look ", "around."])]).await;

    let events = scene.run("/impersonate await=true").await;

    let said: Vec<&Value> = events
        .iter()
        .filter(|(name, _)| name == "output")
        .map(|(_, data)| data)
        .collect();
    assert_eq!(said.len(), 1, "{events:?}");
    assert_eq!(said[0]["text"], "I look around.");
    assert_eq!(scene.texts(), [GREETING], "the chat keeps none of it");
}

/// Writes one connection profile into the settings and selects it, as the
/// connection manager would.
fn profiled(scene: &Scene, name: &str) {
    let path = scene.fixture.data().settings();
    let mut settings: Value = serde_json::from_str(&scene.fixture.text(&path)).expect("JSON");
    settings["extension_settings"]["connectionManager"] = json!({
        "profiles": [{
            "id": "one",
            "name": name,
            "mode": "cc",
            "api": "openrouter",
            "model": "openai/gpt-4o-mini",
        }],
        "selectedProfile": "one",
    });
    std::fs::write(&path, settings.to_string()).expect("the settings are written");
}

#[tokio::test]
async fn profile_genstream_sends_the_answer_out_as_it_arrives() {
    let scene = Scene::asking("script-genstream", vec![quick(&["One ", "two ", "three."])]).await;
    profiled(&scene, "Local");

    let events = scene
        .run("/profile-genstream profile=Local Count to three")
        .await;

    let said: Vec<String> = events
        .iter()
        .filter(|(name, _)| name == "output")
        .map(|(_, data)| data["text"].as_str().expect("text").to_owned())
        .collect();
    assert_eq!(said, ["One ", "two ", "three."]);
    assert_eq!(ended(&events)["pipe"], "One two three.");
}

#[tokio::test]
async fn profile_genstream_refuses_a_profile_nothing_names() {
    let scene = Scene::new("script-genstream-profile").await;

    let events = scene.run("/profile-genstream profile=Nowhere Count").await;

    assert_eq!(events.last().expect("an event").0, "error");
    assert_eq!(ended(&events)["command"], "profile-genstream");
}

/// A card whose description reads a chat variable, so a prompt built for it
/// shows whether the run's own variables reached the builder.
fn moody(scene: &Scene) {
    let card = taverne::format::card::Card {
        name: "Moody".to_owned(),
        description: "The room is {{getvar::mood}}.".to_owned(),
        ..taverne::format::card::Card::default()
    };
    taverne::store::characters::Characters::new(scene.fixture.data())
        .create(&card, None)
        .expect("the card is written");
}

#[tokio::test]
async fn a_variable_the_run_set_is_in_the_prompt_the_generation_builds() {
    let scene = Scene::asking("script-gen-variable", vec![quick(&["Warm indeed."])]).await;
    moody(&scene);

    let events = scene
        .run("/pass {{setvar::mood::warm}} | /gen name=Moody Describe it")
        .await;

    assert_eq!(ended(&events)["pipe"], "Warm indeed.", "{events:?}");
    let fake = scene.fake.as_ref().expect("a fake");
    let said: Vec<String> = fake.bodies()[0]["messages"]
        .as_array()
        .expect("messages")
        .iter()
        .filter_map(|message| message["content"].as_str())
        .map(str::to_owned)
        .collect();
    assert!(
        said.iter().any(|text| text.contains("The room is warm.")),
        "{said:?}"
    );
}

#[tokio::test]
async fn a_variable_the_run_set_outlives_a_generation_that_brought_no_text() {
    let scene = Scene::asking("script-gen-empty", vec![quick(&[])]).await;

    let events = scene
        .run("/pass {{setvar::x::1}} | /gen hi | /pass {{getvar::x}}")
        .await;

    assert_eq!(ended(&events)["pipe"], "1", "{events:?}");
}
