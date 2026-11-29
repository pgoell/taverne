pub mod attachments;

use axum::http::StatusCode;
use serde_json::{Value, json};
use taverne::format::chat::Chat;
use taverne::store::data_dir::Kind;

use super::{BEA, bea, raw, revision_of, route, said, start};
use crate::{CARD, CHAT_NAME, Fixture, ask, delete, get, put};

async fn post(fixture: &Fixture, path: &str, sent: Value) -> (StatusCode, Value) {
    ask(fixture.app(), "POST", path, Some(sent)).await
}

fn file(fixture: &Fixture, chat: &str) -> String {
    let path = fixture
        .data()
        .file(Kind::Chats, &[BEA, &format!("{chat}.jsonl")])
        .unwrap();
    fixture.text(&path)
}

async fn page(fixture: &Fixture, chat: &str) -> Value {
    let (status, page) = get(fixture.app(), &route(BEA, chat, "")).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    page
}

#[tokio::test]
async fn appends_a_message_and_answers_the_next_revision() {
    let fixture = Fixture::new("messages-append");
    bea(&fixture);
    let (chat, revision) = start(&fixture, BEA, json!({})).await;

    let (status, added) = post(
        &fixture,
        &route(BEA, &chat, "/messages"),
        said(&revision, "Hi, Bea."),
    )
    .await;

    assert_eq!(status, StatusCode::CREATED, "{added}");
    assert_eq!(added["index"], 1);
    assert_ne!(added["revision"], revision);
    let read = page(&fixture, &chat).await;
    assert_eq!(read["revision"], added["revision"]);
    assert_eq!(read["messages"][1]["mes"], "Hi, Bea.");
    assert_eq!(read["messages"][1]["is_user"], true);
    assert_eq!(read["messages"][1]["name"], "User");
}

/// Two tabs read the chat at one revision. The first to write wins, and the
/// second is told, and changes nothing.
#[tokio::test]
async fn a_change_against_a_stale_revision_answers_conflict_and_changes_nothing() {
    let fixture = Fixture::new("messages-stale");
    bea(&fixture);
    let (chat, revision) = start(&fixture, BEA, json!({})).await;
    let messages = route(BEA, &chat, "/messages");

    let (status, _) = post(&fixture, &messages, said(&revision, "first tab")).await;
    assert_eq!(status, StatusCode::CREATED);
    let after_first = file(&fixture, &chat);

    let refused = [
        post(&fixture, &messages, said(&revision, "second tab")).await,
        put(
            fixture.app(),
            &route(BEA, &chat, "/messages/0"),
            json!({"revision": revision, "text": "x"}),
        )
        .await,
        delete(
            fixture.app(),
            &route(BEA, &chat, &format!("/messages/0?revision={revision}")),
        )
        .await,
        put(
            fixture.app(),
            &route(BEA, &chat, "/messages/0/hidden"),
            json!({"revision": revision, "hidden": true}),
        )
        .await,
        post(
            &fixture,
            &route(BEA, &chat, "/messages/0/swipes"),
            json!({"revision": revision, "text": "x"}),
        )
        .await,
        put(
            fixture.app(),
            &route(BEA, &chat, "/messages/0/swipe"),
            json!({"revision": revision, "swipe": 1}),
        )
        .await,
    ];

    for (status, body) in refused {
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
        assert_eq!(body["error"]["code"], "conflict");
    }
    assert_eq!(file(&fixture, &chat), after_first);
}

/// A change made behind taverne's back, by SillyTavern or by hand, moves the
/// revision on as well.
#[tokio::test]
async fn a_change_on_disk_makes_the_revision_stale() {
    let fixture = Fixture::new("messages-on-disk");
    let (_, body, _) = raw(&fixture, &route(CARD, CHAT_NAME, "")).await;
    let revision = revision_of(&body);
    let mut text = fixture.text(&fixture.chat());
    text.push_str("\n{\"name\":\"Ada\",\"is_user\":false,\"mes\":\"written by hand\"}");
    fixture
        .data()
        .write(&fixture.chat(), &mut text.as_bytes())
        .unwrap();

    let (status, _) = post(
        &fixture,
        &route(CARD, CHAT_NAME, "/messages"),
        said(&revision, "late"),
    )
    .await;

    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(fixture.text(&fixture.chat()), text);
}

#[tokio::test]
async fn edits_hides_and_deletes_a_message() {
    let fixture = Fixture::new("messages-edit");
    bea(&fixture);
    let (chat, revision) = start(&fixture, BEA, json!({})).await;
    let (_, added) = post(
        &fixture,
        &route(BEA, &chat, "/messages"),
        said(&revision, "typo"),
    )
    .await;

    let (status, edited) = put(
        fixture.app(),
        &route(BEA, &chat, "/messages/1"),
        json!({"revision": added["revision"], "text": "fixed"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{edited}");
    assert_eq!(page(&fixture, &chat).await["messages"][1]["mes"], "fixed");

    let (status, hidden) = put(
        fixture.app(),
        &route(BEA, &chat, "/messages/1/hidden"),
        json!({"revision": edited["revision"], "hidden": true}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{hidden}");
    assert_eq!(
        page(&fixture, &chat).await["messages"][1]["is_system"],
        true
    );

    let gone = hidden["revision"].as_str().unwrap();
    let (status, _) = delete(
        fixture.app(),
        &route(BEA, &chat, &format!("/messages/7?revision={gone}")),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _) = delete(
        fixture.app(),
        &route(BEA, &chat, &format!("/messages/1?revision={gone}")),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page(&fixture, &chat).await["total"], 1);
}

#[tokio::test]
async fn adds_a_swipe_and_picks_it() {
    let fixture = Fixture::new("messages-swipe");
    bea(&fixture);
    let (chat, revision) = start(&fixture, BEA, json!({})).await;

    let (status, swiped) = post(
        &fixture,
        &route(BEA, &chat, "/messages/0/swipes"),
        json!({"revision": revision, "text": "Another hello."}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{swiped}");
    assert_eq!(swiped["index"], 3);
    assert_eq!(
        page(&fixture, &chat).await["messages"][0]["mes"],
        "Hello, Ada Lovelace."
    );

    let (status, picked) = put(
        fixture.app(),
        &route(BEA, &chat, "/messages/0/swipe"),
        json!({"revision": swiped["revision"], "swipe": 3}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{picked}");
    let greeting = &page(&fixture, &chat).await["messages"][0];
    assert_eq!(greeting["mes"], "Another hello.");
    assert_eq!(greeting["swipe_id"], 3);

    let (status, _) = put(
        fixture.app(),
        &route(BEA, &chat, "/messages/0/swipe"),
        json!({"revision": picked["revision"], "swipe": 9}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _) = put(
        fixture.app(),
        &route(BEA, &chat, "/messages/5/swipe"),
        json!({"revision": picked["revision"], "swipe": 0}),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_greeting_picked_on_the_first_message_and_what_the_user_writes_have_their_macros_resolved()
 {
    let fixture = Fixture::new("messages-macros");
    bea(&fixture);
    let (chat, revision) = start(&fixture, BEA, json!({"greeting": 1})).await;

    let (status, picked) = put(
        fixture.app(),
        &route(BEA, &chat, "/messages/0/swipe"),
        json!({"revision": revision, "swipe": 0}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{picked}");
    let stored = |fixture: &Fixture| {
        let path = fixture
            .data()
            .file(Kind::Chats, &[BEA, &format!("{chat}.jsonl")])
            .unwrap();
        Chat::parse(&fixture.text(&path))
    };
    let file = stored(&fixture);
    let greeting = file.message(0).unwrap();
    assert_eq!(greeting.text(), "Hello, Ada Lovelace.");
    assert_eq!(greeting.swipe(2), Some("Oh, it's you."));

    let (status, sent) = post(
        &fixture,
        &route(BEA, &chat, "/messages"),
        said(picked["revision"].as_str().unwrap(), "Hi, {{char}}."),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{sent}");
    assert_eq!(stored(&fixture).message(1).unwrap().text(), "Hi, Bea.");
    let (status, edited) = put(
        fixture.app(),
        &route(BEA, &chat, "/messages/1"),
        json!({"revision": sent["revision"], "text": "Bye, {{char}}. I am {{user}}."}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{edited}");

    assert_eq!(
        stored(&fixture).message(1).unwrap().text(),
        "Bye, Bea. I am Ada Lovelace."
    );
}

/// A chat SillyTavern wrote holds escapes `serde_json` refuses. A change
/// rewrites the file, and every other message has to leave it as it came.
#[tokio::test]
async fn a_change_leaves_the_other_messages_as_sillytavern_wrote_them() {
    let fixture = Fixture::new("messages-escapes");
    let (_, body, _) = raw(&fixture, &route(CARD, CHAT_NAME, "")).await;
    assert!(body.contains(r#""mes":"half a face: \ud83d""#), "{body}");
    let revision = revision_of(&body);

    let (status, _) = post(
        &fixture,
        &route(CARD, CHAT_NAME, "/messages"),
        said(&revision, "hi"),
    )
    .await;

    assert_eq!(status, StatusCode::CREATED);
    let text = fixture.text(&fixture.chat());
    let lines: Vec<&str> = text.split('\n').collect();
    assert_eq!(
        lines[1],
        r#"{"name":"Ada","is_user":false,"mes":"half a face: \ud83d"}"#
    );
    assert!(
        !lines[0].contains(r#""integrity":"abc""#),
        "a SillyTavern tab that read the old chat is asked before it overwrites: {}",
        lines[0]
    );
}
