use axum::http::StatusCode;
use serde_json::json;

use super::{post, start, with_group};
use crate::{get, put};

#[tokio::test]
async fn sets_the_authors_note_of_a_group_chat_and_reads_it_back() {
    let (fixture, id) = with_group("groups-note").await;
    let (chat, revision) = start(&fixture, &id).await;
    let page = format!("/api/groups/{id}/chats/{chat}");

    let (status, body) = put(
        fixture.app(),
        &format!("{page}/note"),
        json!({
            "revision": revision,
            "prompt": "The hall stays cold.",
            "interval": 2,
            "position": 2,
            "depth": 1,
            "role": 0,
        }),
    )
    .await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body["revision"].is_string(), "{body}");
    let (read, read_back) = get(fixture.app(), &page).await;
    assert_eq!(read, StatusCode::OK, "{read_back}");
    assert_eq!(
        read_back["note"],
        json!({
            "prompt": "The hall stays cold.",
            "interval": 2,
            "position": 2,
            "depth": 1,
            "role": 0,
        }),
        "{read_back}"
    );
}

/// The route reaches only the chats of the group in the path, as every other
/// group chat route does.
#[tokio::test]
async fn sets_no_authors_note_on_a_chat_of_another_group() {
    let (fixture, id) = with_group("groups-note-elsewhere").await;
    let (chat, revision) = start(&fixture, &id).await;
    let (made, other) = post(fixture.app(), "/api/groups", json!({"name": "Elsewhere"})).await;
    assert_eq!(made, StatusCode::CREATED, "{other}");
    let elsewhere = other["id"].as_str().expect("an id");

    let (status, body) = put(
        fixture.app(),
        &format!("/api/groups/{elsewhere}/chats/{chat}/note"),
        json!({
            "revision": revision,
            "prompt": "Written from the wrong group.",
            "interval": 1,
            "position": 1,
            "depth": 4,
            "role": 0,
        }),
    )
    .await;

    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    let (_, page) = get(fixture.app(), &format!("/api/groups/{id}/chats/{chat}")).await;
    assert_eq!(page["note"]["prompt"], "", "the note was written anyway");
}
