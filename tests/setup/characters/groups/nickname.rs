//! A group and its chats when a member goes by a nickname.

use axum::http::StatusCode;
use serde_json::{Value, json};

use super::reply::{Party, contents};
use crate::chats::reply::{MODEL, quick};
use crate::{CARD, CHAT_NAME, Fixture, ask, get};

async fn change(app: axum::Router, card: &str, fields: Value) {
    let path = format!("/api/characters/{card}");
    let (status, body) = ask(app, "PATCH", &path, Some(fields)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn a_members_turn_is_prompted_for_and_spoken_by_the_nickname() {
    let answers = vec![
        quick(&["One."], 0),
        quick(&["Two."], 0),
        quick(&["Three."], 0),
    ];
    let (party, revision) = Party::new("group-nickname", answers, 5).await;
    let fields = json!({"nickname": "Mara", "description": "{{char}} of {{group}}."});
    change(party.app.clone(), "Dot", fields).await;

    let _events = party
        .reply(json!({"revision": revision, "text": "Hello, all.", "model": MODEL}))
        .await;

    let first = contents(&party.fake.bodies()[0]);
    assert!(
        first
            .iter()
            .any(|content| content.contains("Mara of Mara, Bob, Cleo.")),
        "{first:?}"
    );
    let chat = party.file();
    let answer = chat.message(1).expect("the first reply");
    assert_eq!(answer.speaker().name(), &"Mara");
    assert_eq!(answer.avatar(), Some("Dot.png"));
}

#[tokio::test]
async fn a_group_opens_on_the_nickname_and_a_converted_chat_keeps_the_card_in_its_title() {
    let fixture = Fixture::new("groups-nickname");
    let fields = json!({"nickname": "Mara", "first_mes": "I am {{char}}."});
    change(fixture.app(), CARD, fields).await;

    let path = format!(
        "/api/characters/{CARD}/chats/{}/group",
        CHAT_NAME.replace(' ', "%20")
    );
    let (status, group) = ask(fixture.app(), "POST", &path, Some(Value::Null)).await;
    assert_eq!(status, StatusCode::CREATED, "{group}");
    assert_eq!(group["name"], format!("Group: {CARD}"));
    let id = group["id"].as_str().expect("an id");
    let chats = format!("/api/groups/{id}/chats");
    let copied = group["chat_id"].as_str().expect("a chat");
    let (_, converted, _) = crate::chats::raw(&fixture, &format!("{chats}/{copied}")).await;
    assert!(converted.contains(r#""name":"Mara""#), "{converted}");

    let (status, made) = ask(fixture.app(), "POST", &chats, Some(json!({}))).await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    let opened = made["name"].as_str().expect("a chat").replace(' ', "%20");
    let (_, page) = get(fixture.app(), &format!("{chats}/{opened}")).await;
    assert_eq!(page["messages"][0]["name"], "Mara", "{page}");
    assert_eq!(page["messages"][0]["mes"], "I am Mara.");
}
