//! The quick replies a group's reply runs on its own.

use axum::http::StatusCode;
use serde_json::json;
use taverne::format::card::Card;
use taverne::store::characters::Characters;
use taverne::store::chats::{Chats, Folder, Revision};
use taverne::store::data_dir::Kind;

use super::reply::{CHAT, Party, contents};
use crate::chats::reply::{MODEL, quick};
use crate::{ask, named};

/// The party with Dot's card reading the chat variable `mood`, and a quick
/// reply that sets it to `happy` before each generation.
async fn moody(label: &str) -> (Party, String) {
    let answers = vec![
        quick(&["One."], 0),
        quick(&["Two."], 0),
        quick(&["Three."], 0),
    ];
    let (party, revision) = Party::new(label, answers, 5).await;
    let data = party.fixture.data();
    Characters::new(data.clone())
        .edit(
            "Dot",
            &Card {
                name: "Dot".to_owned(),
                description: "Dot feels {{getvar::mood}}.".to_owned(),
                ..Card::default()
            },
        )
        .expect("the card is edited");
    let set = json!({
        "version": 2,
        "name": "Auto",
        "disableSend": false,
        "qrList": [{
            "id": 1,
            "label": "Mood",
            "title": "",
            "message": "/setvar key=mood happy",
            "contextList": [],
            "preventAutoExecute": false,
            "isHidden": false,
            "executeBeforeGeneration": true,
        }],
        "idIndex": 2,
    });
    data.write(
        &named(&data, Kind::QuickReplies, "Auto.json"),
        &mut set.to_string().as_bytes(),
    )
    .expect("the set is written");
    let mut settings = party.fixture.settings();
    settings["extension_settings"]["quickReplyV2"] = json!({
        "isEnabled": true,
        "config": {"setList": [{"set": "Auto", "isVisible": true}]},
    });
    data.write(&data.settings(), &mut settings.to_string().as_bytes())
        .expect("the settings are written");
    (party, revision)
}

#[tokio::test]
async fn what_a_before_generation_reply_writes_is_in_the_first_members_prompt() {
    let (party, revision) = moody("group-qr-before").await;

    let events = party
        .reply(json!({"revision": revision, "text": "Hello, all.", "model": MODEL}))
        .await;

    let errors: Vec<_> = events
        .iter()
        .filter(|(name, data)| name == "done" && !data["error"].is_null())
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
    let bodies = party.fake.bodies();
    let dot = contents(&bodies[0]);
    assert!(
        dot.iter().any(|text| text.contains("Dot feels happy.")),
        "{dot:?}"
    );
}

#[tokio::test]
async fn a_group_reply_the_route_refuses_runs_no_before_generation_reply() {
    let (party, revision) = moody("group-qr-refused").await;
    let unchanged = opened(&party);

    let (status, _) = ask(
        party.app.clone(),
        "POST",
        &party.path(""),
        Some(json!({"revision": revision, "kind": "impersonate", "text": "", "model": MODEL})),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(opened(&party), unchanged);
}

fn opened(party: &Party) -> Revision {
    Chats::new(party.fixture.data())
        .open(Folder::Group, CHAT)
        .expect("the chat opens")
        .revision
}
