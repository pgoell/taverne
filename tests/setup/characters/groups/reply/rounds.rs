//! A group's auto rounds, which go on until stopped or nobody reads them.

use std::time::Duration;

use axum::http::StatusCode;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use taverne::store::chats::Groups;
use tower::ServiceExt;

use super::{Party, named};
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
