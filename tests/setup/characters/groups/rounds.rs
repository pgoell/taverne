//! A group's auto rounds that start with nobody picked.

use std::time::Duration;

use serde_json::{Value, json};
use taverne::store::chats::Groups;

use super::reply::Party;
use crate::chats::reply::fake::Answer;
use crate::chats::reply::{MODEL, quick, streamed};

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
