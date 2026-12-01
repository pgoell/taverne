use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use taverne::format::card::Card;
use taverne::store::characters::Characters;
use tower::ServiceExt;

use crate::{Fixture, ask};

mod files;
mod forks;
pub mod messages;
mod metadata;
pub(crate) mod reply;
pub(crate) mod script;

/// A card with a first message and two alternate greetings.
pub const BEA: &str = "Bea";

/// Makes the [`BEA`] card in the fixture's folder.
pub fn bea(fixture: &Fixture) {
    let card = Card {
        name: BEA.to_owned(),
        first_mes: "Hello, {{user}}.".to_owned(),
        alternate_greetings: vec!["Hi there.".to_owned(), "Oh, it's you.".to_owned()],
        ..Card::default()
    };
    Characters::new(fixture.data())
        .create(&card, None)
        .expect("the card is written");
}

/// The path of a chat route, with the chat's spaces percent-encoded.
pub fn route(card: &str, chat: &str, rest: &str) -> String {
    format!(
        "/api/characters/{card}/chats/{}{rest}",
        chat.replace(' ', "%20")
    )
}

/// Starts a chat with `card` as `sent` asks, and answers its name and
/// revision.
pub async fn start(fixture: &Fixture, card: &str, sent: Value) -> (String, String) {
    let (status, body) = ask(
        fixture.app(),
        "POST",
        &format!("/api/characters/{card}/chats"),
        Some(sent),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    (
        body["name"].as_str().expect("a name").to_owned(),
        body["revision"].as_str().expect("a revision").to_owned(),
    )
}

/// Sends a request with no body and answers the body as text, for an answer
/// that holds what `serde_json` cannot read, or that is no JSON at all.
pub async fn raw(fixture: &Fixture, path: &str) -> (StatusCode, String, Option<String>) {
    let answer = fixture
        .app()
        .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
        .await
        .expect("an answer");
    let status = answer.status();
    let kind = answer
        .headers()
        .get("content-type")
        .map(|value| value.to_str().unwrap().to_owned());
    let bytes = answer.into_body().collect().await.unwrap().to_bytes();
    (status, String::from_utf8(bytes.to_vec()).unwrap(), kind)
}

/// A user message to append against `revision`.
pub fn said(revision: &str, text: &str) -> Value {
    json!({"revision": revision, "name": "User", "is_user": true, "text": text})
}

/// The revision in a page read with [`raw`].
pub fn revision_of(body: &str) -> String {
    body.split(r#""revision":""#)
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .expect("a revision")
        .to_owned()
}
