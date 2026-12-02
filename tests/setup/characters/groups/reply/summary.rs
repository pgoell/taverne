//! The running summary of a group's chat: made once a round by a quiet
//! prompt built for the member a quiet turn goes to, kept on the message
//! before the round's last reply, and sent with the rounds after it.

use std::time::Duration;

use axum::http::StatusCode;
use serde_json::{Value, json};

use super::super::super::super::chats::reply::fake::{Answer, reply as pieces};
use super::{MODEL, Party, contents, named, quick};
use crate::ask;

/// Sets the summary settings `changed` names.
async fn summaries(party: &Party, changed: Value) {
    let (status, body) = ask(
        party.app.clone(),
        "PUT",
        "/api/summary/settings",
        Some(changed),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

/// The summary each message of the group's chat holds.
fn memories(party: &Party) -> Vec<Option<String>> {
    party
        .file()
        .messages()
        .map(|message| {
            message
                .extra()
                .and_then(|extra| extra.get("memory"))
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .collect()
}

/// Waits until a message of the chat holds a summary.
async fn summarised(party: &Party) -> Vec<Option<String>> {
    for _ in 0..400 {
        let held = memories(party);
        if held.iter().any(Option::is_some) {
            return held;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("no summary was kept");
}

/// A stream that takes long enough for the round it follows to have ended.
fn later(texts: &[&str]) -> Answer {
    Answer::Stream {
        pieces: pieces(texts, 0),
        pause: Duration::from_millis(300),
    }
}

#[tokio::test]
async fn a_round_past_the_interval_is_summarised_once_and_the_next_round_carries_it() {
    let answers = vec![
        quick(&["One."], 0),
        quick(&["Two."], 0),
        quick(&["Three."], 0),
        later(&["Dot met Bob."]),
        quick(&["Four."], 0),
        quick(&["Five."], 0),
        quick(&["Six."], 0),
    ];
    let (party, revision) = Party::new("group-summary-round", answers, 5).await;
    summaries(
        &party,
        json!({"source": "main", "promptInterval": 4, "promptWords": 50, "prompt": "Sum up in {{words}} words.", "template": "[Summary: {{summary}}]", "position": 0}),
    )
    .await;

    let events = party
        .reply(json!({"revision": revision, "text": "Hello, all.", "model": MODEL}))
        .await;

    assert_eq!(named(&events, "round").len(), 1);
    assert!(
        memories(&party).iter().all(Option::is_none),
        "the round's own stream ended while the summary was still being made"
    );
    let held = summarised(&party).await;
    assert_eq!(
        held,
        [None, None, Some("Dot met Bob.".to_owned()), None],
        "the summary goes on the message before the round's last reply"
    );
    let asked = party.fake.bodies()[3]["messages"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    assert_eq!(asked["role"], "system");
    assert_eq!(asked["content"], "Sum up in 50 words.");

    let (status, shown) = ask(party.app.clone(), "GET", &party.chat_path("/summary"), None).await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    assert_eq!(shown["summary"], "Dot met Bob.");
    assert_eq!(shown["index"], 2);
    party
        .reply(json!({"revision": shown["revision"], "text": "And now?", "model": MODEL}))
        .await;
    let next = contents(&party.fake.bodies()[4]);
    assert!(
        next.contains(&"[Summary: Dot met Bob.]".to_owned()),
        "the next round's prompt carries the summary: {next:?}"
    );
    assert_eq!(
        party.fake.bodies().len(),
        7,
        "one summary a round, not one a member"
    );
}

#[tokio::test]
async fn the_summary_prompt_is_built_for_the_member_a_quiet_turn_goes_to() {
    let answers = vec![
        quick(&["One."], 0),
        quick(&["Two."], 0),
        quick(&["Three."], 0),
        quick(&["Cleo climbed."], 0),
    ];
    let (party, revision) = Party::new("group-summary-speaker", answers, 5).await;
    summaries(&party, json!({"source": "main", "promptInterval": 4})).await;

    party
        .reply(json!({"revision": revision, "text": "Hello, all.", "model": MODEL}))
        .await;
    assert_eq!(
        summarised(&party).await[2].as_deref(),
        Some("Cleo climbed.")
    );

    let asked = contents(&party.fake.bodies()[3]);
    assert!(
        asked.iter().any(|text| text.contains("Cleo climbs.")),
        "Cleo spoke last, so a swipe would be hers and the quiet turn is too: {asked:?}"
    );
    assert!(
        !asked.iter().any(|text| text.contains("Dot counts.")),
        "{asked:?}"
    );
}

#[tokio::test]
async fn a_group_summary_is_made_on_demand_written_by_hand_and_taken_back() {
    let answers = vec![
        quick(&["One."], 0),
        quick(&["Two."], 0),
        quick(&["Three."], 0),
        quick(&["Forced."], 0),
    ];
    let (party, revision) = Party::new("group-summary-routes", answers, 5).await;
    party
        .reply(json!({"revision": revision, "text": "Hello, all.", "model": MODEL}))
        .await;

    let (status, forced) = ask(
        party.app.clone(),
        "POST",
        &party.chat_path(&format!("/summary?model={MODEL}")),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{forced}");
    assert_eq!(forced["summary"], "Forced.");
    assert_eq!(forced["index"], 2);

    let (status, written) = ask(
        party.app.clone(),
        "PUT",
        &party.chat_path("/summary"),
        Some(json!({"revision": forced["revision"], "text": "By hand."})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{written}");
    assert_eq!(written["summary"], "By hand.");

    let revision = written["revision"].as_str().unwrap();
    let (status, restored) = ask(
        party.app.clone(),
        "DELETE",
        &party.chat_path(&format!("/summary?revision={revision}")),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{restored}");
    assert_eq!(restored["summary"], Value::Null);
    assert!(memories(&party).iter().all(Option::is_none));
}

#[tokio::test]
async fn another_groups_route_reaches_no_chat_of_this_one() {
    let (party, _revision) = Party::new("group-summary-fence", Vec::new(), 5).await;

    let (status, body) = ask(
        party.app.clone(),
        "GET",
        &format!("/api/groups/no-such-group/chats/{}/summary", "Tea%20time"),
        None,
    )
    .await;

    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
}
