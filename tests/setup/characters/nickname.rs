//! A card named after its scenario, whose nickname is the character's name.

use axum::http::StatusCode;
use serde_json::{Value, json};
use taverne::format::card::Card;
use taverne::store::characters::Characters;

use crate::chats::reply::{MODEL, Scene, quick};
use crate::chats::{BEA, start};
use crate::{CARD, Fixture, ask, get, send};

const INN: &str = "The Haunted Inn";
const ROUTE: &str = "/api/characters/The%20Haunted%20Inn";

fn inn(fixture: &Fixture) {
    let card = Card {
        name: INN.to_owned(),
        nickname: Some("Mara".to_owned()),
        first_mes: "I am {{char}}.".to_owned(),
        ..Card::default()
    };
    Characters::new(fixture.data())
        .create(&card, None)
        .expect("the card is written");
}

async fn first_message(fixture: &Fixture, chat: &str) -> Value {
    let path = format!("{ROUTE}/chats/{}", chat.replace(' ', "%20"));
    let (status, page) = get(fixture.app(), &path).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    page["messages"][0].clone()
}

#[tokio::test]
async fn a_nickname_is_set_and_cleared_by_a_change() {
    let fixture = Fixture::new("nickname-change");
    let path = format!("/api/characters/{CARD}");
    for (sent, chat_name) in [
        (json!("Countess"), "Countess"),
        (json!(""), CARD),
        (json!("Countess"), "Countess"),
        (Value::Null, CARD),
    ] {
        let change = Some(json!({"nickname": sent}));

        let (status, body) = ask(fixture.app(), "PATCH", &path, change).await;

        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["card"]["data"]["nickname"], sent);
        assert_eq!(body["card"]["data"]["name"], CARD);
        let stored = Characters::new(fixture.data()).read(CARD).expect("a card");
        assert_eq!(stored.card.chat_name(), chat_name);
    }
}

#[tokio::test]
async fn a_new_chat_is_filed_under_the_card_and_opened_by_the_nickname() {
    let fixture = Fixture::new("nickname-greeting");
    inn(&fixture);

    let (chat, _) = start(&fixture, "The%20Haunted%20Inn", json!({})).await;

    assert!(chat.starts_with(&format!("{INN} - ")), "{chat}");
    let greeting = first_message(&fixture, &chat).await;
    assert_eq!(greeting["name"], "Mara");
    assert_eq!(greeting["mes"], "I am Mara.");
}

#[tokio::test]
async fn an_imported_chat_is_filed_under_the_card_and_spoken_by_the_nickname() {
    let fixture = Fixture::new("nickname-import");
    inn(&fixture);
    let ooba = br#"{"data_visible":[["","Hello."]]}"#.to_vec();

    let (status, _, body) = send(
        fixture.app(),
        "POST",
        &format!("{ROUTE}/imports"),
        "application/json",
        ooba,
    )
    .await;

    assert_eq!(status, StatusCode::CREATED);
    let body: Value = serde_json::from_slice(&body).expect("a JSON body");
    let chat = body["names"][0].as_str().expect("a name");
    assert!(chat.starts_with(&format!("{INN} - ")), "{chat}");
    assert_eq!(first_message(&fixture, chat).await["name"], "Mara");
}

#[tokio::test]
async fn a_reply_is_prompted_for_and_spoken_by_the_nickname() {
    let (scene, revision) = Scene::new("nickname-reply", vec![quick(&["Good evening."], 0)]).await;
    let change = json!({"nickname": "Mara", "description": "{{char}} keeps the inn."});
    let path = format!("/api/characters/{BEA}");
    let (status, _) = ask(scene.app.clone(), "PATCH", &path, Some(change)).await;
    assert_eq!(status, StatusCode::OK);

    let _events = scene
        .reply(json!({"revision": revision, "text": "Hello.", "model": MODEL}))
        .await;

    let prompt = scene.fake.bodies()[0]["messages"].to_string();
    assert!(prompt.contains("Mara keeps the inn."), "{prompt}");
    assert!(!prompt.contains(BEA), "{prompt}");
    let chat = scene.file();
    let answer = chat.message(chat.len() - 1).expect("the reply");
    assert_eq!(answer.speaker().name(), &"Mara");
    assert_eq!(answer.text(), "Good evening.");
}
