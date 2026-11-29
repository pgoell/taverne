use axum::http::StatusCode;
use serde_json::{Value, json};
use taverne::api::app::document;

use super::{post, start, with_group};
use crate::chats::route;
use crate::{CARD, CHAT_NAME, Fixture, ask, get, put};

async fn page(fixture: &Fixture, id: &str, chat: &str) -> Value {
    let (status, page) = get(
        fixture.app(),
        &format!("/api/groups/{id}/chats/{chat}?limit=10"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    page
}

fn revision(body: &Value) -> String {
    body["revision"].as_str().expect("a revision").to_owned()
}

#[tokio::test]
async fn adds_a_members_message_under_the_members_picture() {
    let (fixture, id) = with_group("group-messages-append").await;
    let (chat, seen) = start(&fixture, &id).await;

    let (status, added) = post(
        fixture.app(),
        &format!("/api/groups/{id}/chats/{chat}/messages"),
        json!({"revision": seen, "name": "Cleo", "text": "Hush.", "avatar": "Cleo.png"}),
    )
    .await;

    assert_eq!(status, StatusCode::CREATED, "{added}");
    assert_eq!(added["index"], 2);
    let page = page(&fixture, &id, &chat).await;
    assert_eq!(page["revision"], added["revision"]);
    let message = &page["messages"][2];
    assert_eq!(message["name"], "Cleo");
    assert_eq!(message["mes"], "Hush.");
    assert_eq!(message["original_avatar"], "Cleo.png");
    assert_eq!(
        message["force_avatar"],
        "/thumbnail?type=avatar&file=Cleo.png"
    );
}

#[tokio::test]
async fn refuses_a_message_under_a_picture_that_is_no_members() {
    let (fixture, id) = with_group("group-messages-stranger").await;
    let (chat, seen) = start(&fixture, &id).await;
    let path = format!("/api/groups/{id}/chats/{chat}/messages");

    let (stranger, body) = post(
        fixture.app(),
        &path,
        json!({"revision": seen, "name": "Dora", "text": "Hi.", "avatar": "Dora.png"}),
    )
    .await;
    let (user, _) = post(
        fixture.app(),
        &path,
        json!({"revision": seen, "name": "Me", "is_user": true, "text": "Hi.", "avatar": "Bea.png"}),
    )
    .await;

    assert_eq!(stranger, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(user, StatusCode::BAD_REQUEST);
    assert_eq!(
        page(&fixture, &id, &chat).await["messages"]
            .as_array()
            .expect("the messages")
            .len(),
        2,
        "a refused message was written"
    );
}

#[tokio::test]
async fn a_characters_chat_takes_no_member_picture() {
    let fixture = Fixture::new("group-messages-character-avatar");
    let before = fixture.text(&fixture.chat());

    let (status, body) = post(
        fixture.app(),
        &route(CARD, CHAT_NAME, "/messages"),
        json!({"revision": "any", "name": "Bea", "text": "Hi.", "avatar": "Bea.png"}),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(fixture.text(&fixture.chat()), before);
}

#[tokio::test]
async fn edits_hides_swipes_and_deletes_a_group_chats_messages() {
    let (fixture, id) = with_group("group-messages-change").await;
    let (chat, seen) = start(&fixture, &id).await;
    let at = |tail: &str| format!("/api/groups/{id}/chats/{chat}/messages/0{tail}");

    let (status, edited) = put(
        fixture.app(),
        &at(""),
        json!({"revision": seen, "text": "Hello again."}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{edited}");
    let (status, hidden) = put(
        fixture.app(),
        &at("/hidden"),
        json!({"revision": revision(&edited), "hidden": true}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{hidden}");
    let (status, swiped) = post(
        fixture.app(),
        &at("/swipes"),
        json!({"revision": revision(&hidden), "text": "Hey."}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{swiped}");
    let (status, picked) = put(
        fixture.app(),
        &at("/swipe"),
        json!({"revision": revision(&swiped), "swipe": swiped["index"]}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{picked}");

    let message = &page(&fixture, &id, &chat).await["messages"][0];
    assert_eq!(message["mes"], "Hey.");
    assert_eq!(message["is_system"], true);
    assert_eq!(message["swipes"][0], "Hello again.");

    let (status, gone) = ask(
        fixture.app(),
        "DELETE",
        &format!("{}?revision={}", at(""), revision(&picked)),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{gone}");
    let page = page(&fixture, &id, &chat).await;
    let messages = page["messages"].as_array().expect("the messages");
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0]["name"], "Cleo");
}

#[tokio::test]
async fn changes_no_chat_of_another_group() {
    let (fixture, id) = with_group("group-messages-fence").await;
    let (chat, seen) = start(&fixture, &id).await;
    let (status, other) = post(fixture.app(), "/api/groups", json!({"name": "Elsewhere"})).await;
    assert_eq!(status, StatusCode::CREATED);
    let elsewhere = other["id"].as_str().expect("an id");

    let (status, body) = put(
        fixture.app(),
        &format!("/api/groups/{elsewhere}/chats/{chat}/messages/0"),
        json!({"revision": seen, "text": "Taken over."}),
    )
    .await;

    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(page(&fixture, &id, &chat).await["revision"], seen.as_str());
}

#[test]
fn the_document_describes_every_group_message_route() {
    let api: Value = serde_json::from_str(document()).expect("JSON");
    let messages = "/api/groups/{group}/chats/{chat}/messages";
    let one = format!("{messages}/{{index}}");

    for (path, method, operation) in [
        (messages.to_owned(), "post", "appendGroupMessage"),
        (one.clone(), "put", "editGroupMessage"),
        (one.clone(), "delete", "deleteGroupMessage"),
        (format!("{one}/hidden"), "put", "hideGroupMessage"),
        (format!("{one}/swipes"), "post", "addGroupSwipe"),
        (format!("{one}/swipe"), "put", "pickGroupSwipe"),
    ] {
        let found = &api["paths"][path.as_str()][method];
        assert!(found.is_object(), "{method} {path} is undocumented");
        assert_eq!(found["tags"], json!(["groups"]), "{method} {path}");
        assert_eq!(found["operationId"], operation, "{method} {path}");
    }
}
