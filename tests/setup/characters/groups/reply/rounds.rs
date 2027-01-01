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
use crate::chats::reply::fake::Answer;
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

/// A party that said hello and had its first round, and the revision then.
async fn answered(label: &str, next: Vec<Answer>) -> (Party, Value) {
    let mut answers = vec![
        quick(&["One."], 0),
        quick(&["Two."], 0),
        quick(&["Three."], 0),
    ];
    answers.extend(next);
    let (party, revision) = Party::new(label, answers, 5).await;
    let first = party
        .reply(json!({"revision": revision, "text": "Hello, all.", "model": MODEL}))
        .await;
    (party, named(&first, "round")[0]["revision"].clone())
}

fn texts(party: &Party) -> Vec<String> {
    party.said().into_iter().map(|(_, text)| text).collect()
}

#[tokio::test]
async fn a_regenerate_the_provider_refuses_keeps_the_last_round() {
    let refused = json!({"error": {"code": 402, "message": "no credit"}}).to_string();
    let (party, revision) =
        answered("group-regenerate-refused", vec![Answer::Body(402, refused)]).await;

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
    let (party, revision) = answered("group-regenerate-stopped", vec![silent]).await;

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
    let (party, revision) = answered(
        "group-regenerate-midway",
        vec![quick(&["Uno."], 0), Answer::Body(500, "{}".to_owned())],
    )
    .await;

    party
        .reply(json!({"revision": revision, "kind": "regenerate", "model": MODEL}))
        .await;

    assert_eq!(texts(&party), ["Hello, all.", "Uno."]);
}

/// A group's greetings carry no `gen_id`, so nothing says they belong together
/// and a regenerate takes the last of them alone.
#[tokio::test]
async fn regenerating_a_greeting_keeps_the_greetings_before_it() {
    let answers = vec![
        quick(&["Uno."], 0),
        quick(&["Dos."], 0),
        quick(&["Tres."], 0),
    ];
    let (party, _) = Party::new("group-regenerate-greetings", answers, 5).await;
    let lines = [
        json!({"user_name": "User", "character_name": "unused", "chat_metadata": {}}),
        json!({"name": "Dot", "is_user": false, "mes": "Welcome.", "extra": {"gen_id": 7}}),
        json!({"name": "Bob", "is_user": false, "mes": "Cake?", "extra": {}}),
        json!({"name": "Cleo", "is_user": false, "mes": "Up here!", "extra": {}}),
    ]
    .map(|line| line.to_string())
    .join("\n");
    let data = party.fixture.data();
    let path = data
        .file(Kind::GroupChats, &[&format!("{CHAT}.jsonl")])
        .unwrap();
    data.write(&path, &mut lines.as_bytes()).unwrap();
    let revision = Chats::new(data)
        .open(Folder::Group, CHAT)
        .unwrap()
        .revision
        .to_string();

    party
        .reply(json!({"revision": revision, "kind": "regenerate", "model": MODEL}))
        .await;

    assert_eq!(
        texts(&party),
        ["Welcome.", "Cake?", "Uno.", "Dos.", "Tres."]
    );
}
