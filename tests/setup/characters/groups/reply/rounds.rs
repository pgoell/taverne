//! A group's auto rounds, which go on until stopped or nobody reads them.

use std::time::Duration;

use axum::http::StatusCode;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use taverne::store::chats::{Chats, Folder, Groups};
use taverne::store::data_dir::Kind;
use tower::ServiceExt;

use super::{CHAT, Party, named};
use crate::ask;
use crate::chats::reply::fake::{Answer, data};
use crate::chats::reply::{MODEL, posted, quick, slow, streamed};

#[tokio::test]
async fn a_later_auto_round_is_answered_when_the_first_picked_nobody() {
    let answers: Vec<Answer> = (0..30)
        .map(|turn| quick(&[&format!("Line {turn}.")], 0))
        .collect();
    let (party, revision) = Party::new("group-auto-manual", answers, 0).await;
    let groups = Groups::new(party.fixture.data());
    let group = groups.list().expect("the groups").remove(0);
    let mut fields = group.into_fields();
    fields.insert("activation_strategy".to_owned(), Value::from(2));
    let manual = taverne::store::chats::Group::from_fields(fields).expect("a group");
    groups.save(&manual).expect("the group is saved");

    let events = tokio::time::timeout(
        Duration::from_secs(20),
        party.stopped(
            json!({"revision": revision, "text": "Go on.", "model": MODEL, "auto": true}),
            |read| read.contains("event: done"),
        ),
    )
    .await
    .expect("a later round answers");

    assert!(
        !events.iter().any(|(name, _)| name == "failed"),
        "{events:?}"
    );
    assert!(streamed(&events).starts_with("Line 0."), "{events:?}");
}

#[tokio::test]
async fn auto_mode_keeps_the_rounds_going_until_stopped() {
    let answers: Vec<Answer> = (0..30)
        .map(|turn| quick(&[&format!("Line {turn}.")], 0))
        .collect();
    let (party, revision) = Party::new("group-auto", answers, 0).await;

    let events = party
        .stopped(
            json!({"revision": revision, "text": "Go on.", "model": MODEL, "auto": true}),
            |read| read.matches("event: round").count() >= 2,
        )
        .await;

    assert!(named(&events, "round").len() >= 2, "{events:?}");
    let said = party.said();
    assert_eq!(said[0].1, "Go on.");
    assert!(said.len() >= 7, "two rounds of three answered: {said:?}");
    assert!(streamed(&events).starts_with("Line 0."));
}

#[tokio::test]
async fn a_reader_that_goes_away_lets_the_round_end_and_starts_no_new_one() {
    let mut answers = vec![quick(&["One."], 0), slow(), quick(&["Three."], 0)];
    answers.extend((0..3).map(|turn| quick(&[&format!("Again {turn}.")], 0)));
    let (party, revision) = Party::new("group-gone", answers, 0).await;
    let answer = party
        .app
        .clone()
        .oneshot(posted(
            &party.path(""),
            &json!({"revision": revision, "text": "Hello, all.", "model": MODEL, "auto": true}),
        ))
        .await
        .unwrap();
    let mut body = answer.into_body();
    let mut read = String::new();
    while read
        .split("event: speaker")
        .nth(2)
        .is_none_or(|second| !second.contains("event: text"))
    {
        let frame = body.frame().await.unwrap().unwrap();
        if let Some(data) = frame.data_ref() {
            read.push_str(std::str::from_utf8(data).unwrap());
        }
    }

    drop(body);

    let mut said = party.said();
    for _ in 0..1000 {
        if said.len() >= 4 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
        said = party.said();
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    let said = party.said();
    assert_eq!(said.len(), 4, "{said:?}");
    assert_eq!(said[1], ("Dot".to_owned(), "One.".to_owned()));
    assert_eq!(said[2].0, "Bob");
    assert!(
        said[2].1.ends_with("w199"),
        "the turn stopped early: {said:?}"
    );
    assert_eq!(said[3], ("Cleo".to_owned(), "Three.".to_owned()));
    assert_eq!(party.fake.bodies().len(), 3, "no new round started");
    let (status, _) = ask(party.app.clone(), "DELETE", &party.path(""), None).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "nothing is under way any more"
    );
}

async fn legacy_round(label: &str, answers: Vec<Answer>) -> (Party, String) {
    let (party, _) = Party::new(label, answers, 5).await;
    let revision = seed_round(&party, json!({}), json!({}));
    (party, revision)
}

fn seed_round(party: &Party, first: Value, last: Value) -> String {
    let lines = [
        json!({"user_name": "User", "character_name": "unused", "chat_metadata": {}}),
        json!({"name": "User", "is_user": true, "mes": "Hello, all."}),
        json!({"name": "Alice", "is_user": false, "mes": "One.", "extra": first}),
        json!({"name": "Bob", "is_user": false, "mes": "Two."}),
        json!({"name": "Cleo", "is_user": false, "mes": "Three.", "extra": last}),
    ]
    .map(|line| line.to_string())
    .join("\n");
    let data = party.fixture.data();
    let path = data
        .file(Kind::GroupChats, &[&format!("{CHAT}.jsonl")])
        .unwrap();
    data.write(&path, &mut lines.as_bytes()).unwrap();
    Chats::new(data)
        .open(Folder::Group, CHAT)
        .unwrap()
        .revision
        .to_string()
}

fn texts(party: &Party) -> Vec<String> {
    party.said().into_iter().map(|(_, text)| text).collect()
}

#[tokio::test]
async fn a_regenerate_the_provider_refuses_keeps_the_last_round() {
    let refused = json!({"error": {"code": 402, "message": "no credit"}}).to_string();
    let (party, revision) =
        legacy_round("group-regenerate-refused", vec![Answer::Body(402, refused)]).await;

    let events = party
        .reply(json!({"revision": revision, "kind": "regenerate", "model": MODEL}))
        .await;

    assert_eq!(named(&events, "done")[0]["finish"], "failed", "{events:?}");
    assert_eq!(texts(&party), ["Hello, all.", "One.", "Two.", "Three."]);
}

#[tokio::test]
async fn a_regenerate_stopped_before_it_says_anything_keeps_the_last_round() {
    let silent = Answer::Stream {
        pieces: vec![": waiting\n\n".to_owned(); 200],
        pause: Duration::from_millis(20),
    };
    let (party, revision) = legacy_round("group-regenerate-stopped", vec![silent]).await;

    party
        .stopped(
            json!({"revision": revision, "kind": "regenerate", "model": MODEL}),
            |read| read.contains("event: speaker"),
        )
        .await;

    assert_eq!(texts(&party), ["Hello, all.", "One.", "Two.", "Three."]);
}

/// The first answer takes the whole round's place, so what a later member
/// fails to say leaves the answers before it.
#[tokio::test]
async fn a_regenerate_that_fails_midway_keeps_what_was_answered() {
    let (party, revision) = legacy_round(
        "group-regenerate-midway",
        vec![quick(&["Uno."], 0), Answer::Body(500, "{}".to_owned())],
    )
    .await;

    party
        .reply(json!({"revision": revision, "kind": "regenerate", "model": MODEL}))
        .await;

    assert_eq!(texts(&party), ["Hello, all.", "Uno."]);
}

#[tokio::test]
async fn regenerating_a_legacy_round_replaces_every_answer_since_the_user() {
    let answers = vec![
        quick(&["Uno."], 0),
        quick(&["Dos."], 0),
        quick(&["Tres."], 0),
    ];
    let (party, revision) = legacy_round("group-regenerate-legacy", answers).await;

    party
        .reply(json!({"revision": revision, "kind": "regenerate", "model": MODEL}))
        .await;

    assert_eq!(texts(&party), ["Hello, all.", "Uno.", "Dos.", "Tres."]);
}

#[tokio::test]
async fn regenerating_passes_a_missing_id_and_stops_at_a_different_id() {
    let (party, _) = Party::new("group-regenerate-mixed", Vec::new(), 5).await;
    let revision = seed_round(&party, json!({"gen_id": 7}), json!({"gen_id": 8}));

    let (status, body) = ask(
        party.app.clone(),
        "POST",
        &party.path("/prompt"),
        Some(json!({"revision": revision, "kind": "regenerate", "model": MODEL})),
    )
    .await;

    assert_eq!(status, StatusCode::OK, "{body}");
    let prompt = super::contents(&body).join("\n");
    assert!(prompt.contains("One."), "{prompt}");
    assert!(
        !prompt.contains("Two.") && !prompt.contains("Three."),
        "{prompt}"
    );
}

/// A round that calls `roll_dice`, after `reasoning` when there is any.
fn rolls(reasoning: &str) -> Answer {
    let mut pieces = Vec::new();
    if !reasoning.is_empty() {
        pieces.push(data(
            &json!({"choices": [{"index": 0, "delta": {"reasoning": reasoning}}]}),
        ));
    }
    pieces.push(data(
        &json!({"choices": [{"index": 0, "delta": {"tool_calls": [{
        "index": 0, "id": "roll", "type": "function",
        "function": {"name": "roll_dice", "arguments": r#"{"formula":"1d6"}"#}
    }]}, "finish_reason": "tool_calls"}]}),
    ));
    pieces.push("data: [DONE]\n\n".to_owned());
    Answer::Stream {
        pieces,
        pause: Duration::ZERO,
    }
}

async fn legacy_round_with_tools(label: &str, answers: Vec<Answer>) -> (Party, String) {
    let (party, revision) = legacy_round(label, answers).await;
    let path = party
        .fixture
        .data()
        .file(Kind::OpenAiSettings, &["Default.json"])
        .unwrap();
    let mut preset: Value = serde_json::from_str(&party.fixture.text(&path)).unwrap();
    preset["function_calling"] = json!(true);
    std::fs::write(&path, preset.to_string()).unwrap();
    (party, revision)
}

fn chat_text(party: &Party) -> String {
    let path = party
        .fixture
        .data()
        .file(Kind::GroupChats, &[&format!("{CHAT}.jsonl")])
        .unwrap();
    party.fixture.text(&path)
}

#[tokio::test]
async fn a_failed_follow_up_after_a_tool_only_regenerate_keeps_the_file_intact() {
    for reasoning in ["", "Dice first."] {
        let (party, revision) = legacy_round_with_tools(
            &format!("group-regenerate-tools-{}", reasoning.len()),
            vec![rolls(reasoning), Answer::Body(500, "{}".to_owned())],
        )
        .await;
        let before = chat_text(&party);

        let events = party
            .reply(json!({"revision": revision, "kind": "regenerate", "model": MODEL}))
            .await;

        assert_eq!(party.fake.bodies().len(), 2, "{events:?}");
        assert_eq!(named(&events, "done")[0]["finish"], "failed");
        assert_eq!(named(&events, "done")[0]["revision"], revision);
        assert_eq!(chat_text(&party), before);
    }
}

#[tokio::test]
async fn a_follow_up_stopped_after_a_tool_only_regenerate_keeps_the_file_intact() {
    let silent = Answer::Stream {
        pieces: vec![": waiting\n\n".to_owned(); 200],
        pause: Duration::from_millis(20),
    };
    let (party, revision) =
        legacy_round_with_tools("group-regenerate-tools-stopped", vec![rolls(""), silent]).await;
    let before = chat_text(&party);

    let events = party
        .stopped(
            json!({"revision": revision, "kind": "regenerate", "model": MODEL}),
            |read| read.contains("event: tools"),
        )
        .await;

    assert_eq!(named(&events, "done")[0]["finish"], "stopped", "{events:?}");
    assert_eq!(chat_text(&party), before);
}

#[tokio::test]
async fn a_regenerate_puts_its_tool_rounds_in_with_the_text_that_follows() {
    let (party, revision) = legacy_round_with_tools(
        "group-regenerate-tools-kept",
        vec![
            rolls("Dice first."),
            rolls(""),
            quick(&["Uno."], 0),
            quick(&["Dos."], 0),
            quick(&["Tres."], 0),
        ],
    )
    .await;

    let events = party
        .reply(json!({"revision": revision, "kind": "regenerate", "model": MODEL}))
        .await;

    let file = party.file();
    let lines = file.lines();
    let tools = named(&events, "tools");
    assert_eq!(tools.len(), 2, "{events:?}");
    for called in tools {
        assert_eq!(called["failed"], json!([]));
        let index = usize::try_from(called["index"].as_u64().unwrap()).unwrap();
        assert_eq!(called["message"], lines[index], "{index}");
    }
    assert_eq!(named(&events, "done")[0]["index"], 4);
    assert_eq!(lines[1]["extra"]["reasoning"], "Dice first.");
    let said = texts(&party);
    assert_eq!(said.len(), 7, "{said:?}");
    assert_eq!(said[0], "Hello, all.");
    assert_eq!(said[4..], ["Uno.", "Dos.", "Tres."]);
}
