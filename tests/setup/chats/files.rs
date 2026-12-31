use std::fmt::Write as _;

use axum::http::StatusCode;
use serde_json::json;
use taverne::format::chat::Chat;
use taverne::store::data_dir::Kind;

use super::{BEA, bea, raw, route, start};
use crate::{CARD, CHAT_NAME, Fixture, ask, delete, get, put};

#[tokio::test]
async fn lists_the_chats_of_a_card() {
    let fixture = Fixture::new("chats-list");

    let (status, body, _) = raw(&fixture, &format!("/api/characters/{CARD}/chats")).await;

    assert_eq!(status, StatusCode::OK);
    assert!(body.contains(&format!(r#""name":"{CHAT_NAME}""#)), "{body}");
    assert!(body.contains(r#""messages":1"#), "{body}");
    assert!(
        body.contains(r#""last_message":"half a face: \ud83d""#),
        "the last message reaches the client as SillyTavern wrote it: {body}"
    );
}

#[tokio::test]
async fn starts_a_chat_on_the_first_message_with_its_macros_resolved() {
    let fixture = Fixture::new("chats-start");
    bea(&fixture);

    let (name, revision) = start(&fixture, BEA, json!({})).await;

    assert!(name.starts_with("Bea - "), "{name}");
    let (status, page) = get(fixture.app(), &route(BEA, &name, "")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["revision"], revision);
    assert_eq!(page["total"], 1);
    assert_eq!(page["header"]["character_name"], "Bea");
    assert_eq!(page["header"]["user_name"], "Ada Lovelace");
    assert!(page["header"]["chat_metadata"]["integrity"].is_string());
    let greeting = &page["messages"][0];
    assert_eq!(greeting["mes"], "Hello, Ada Lovelace.");
    assert_eq!(greeting["swipe_id"], 0);
    assert_eq!(
        greeting["swipes"],
        json!(["Hello, Ada Lovelace.", "Hi there.", "Oh, it's you."])
    );
}

#[tokio::test]
async fn a_chat_whose_file_still_holds_the_greetings_macros_shows_them_resolved() {
    let fixture = Fixture::new("chats-raw-greeting");
    bea(&fixture);
    let raw_chat = concat!(
        r#"{"user_name":"Ada Lovelace","character_name":"Bea","chat_metadata":{}}"#,
        "\n",
        r#"{"name":"Bea","is_user":false,"is_system":false,"mes":"Hello, {{user}}. I am {{char}}.","extra":{}}"#,
        "\n",
    );
    let path = fixture
        .data()
        .file(Kind::Chats, &[BEA, "Old.jsonl"])
        .expect("a path");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, raw_chat).unwrap();

    let (status, page) = get(fixture.app(), &route(BEA, "Old", "")).await;

    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["messages"][0]["mes"], "Hello, Ada Lovelace. I am Bea.");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), raw_chat);
}

#[tokio::test]
async fn starts_a_chat_on_an_alternate_greeting() {
    let fixture = Fixture::new("chats-start-alternate");
    bea(&fixture);

    let (name, _) = start(&fixture, BEA, json!({"greeting": 2, "name": "Second"})).await;

    assert_eq!(name, "Second");
    let (_, page) = get(fixture.app(), &route(BEA, &name, "")).await;
    assert_eq!(page["messages"][0]["mes"], "Oh, it's you.");
    assert_eq!(page["messages"][0]["swipe_id"], 2);
}

#[tokio::test]
async fn a_greeting_the_card_lacks_or_a_card_that_is_not_there_is_refused() {
    let fixture = Fixture::new("chats-start-refused");
    bea(&fixture);
    let path = format!("/api/characters/{BEA}/chats");

    let (status, body) = ask(fixture.app(), "POST", &path, Some(json!({"greeting": 3}))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");

    let path = "/api/characters/Nobody/chats";
    let (status, _) = ask(fixture.app(), "POST", path, Some(json!({}))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn lists_the_chats_of_every_card_and_finds_words_in_them() {
    let fixture = Fixture::new("chats-recent");
    bea(&fixture);
    let (name, _) = start(&fixture, BEA, json!({"greeting": 1})).await;

    let (status, recent, _) = raw(&fixture, "/api/chats/recent?limit=5").await;
    assert_eq!(status, StatusCode::OK);
    let newest = recent.find(&format!(r#""card":"{BEA}""#));
    let older = recent.find(&format!(r#""card":"{CARD}""#));
    assert!(newest.is_some() && newest < older, "{recent}");

    let (status, found) = get(fixture.app(), "/api/chats/search?q=THERE").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        found,
        json!([{"card": BEA, "group": null, "chat": name, "message": 0, "text": "Hi there."}])
    );
}

/// The issue's bar: a chat of 5000 messages opens on its newest page and
/// sends nothing else.
#[tokio::test]
async fn a_long_chat_opens_on_its_newest_page_alone() {
    let fixture = Fixture::new("chats-long");
    let mut text = r#"{"user_name":"User","character_name":"Ada","chat_metadata":{}}"#.to_owned();
    for at in 0..5000 {
        write!(
            text,
            "\n{{\"name\":\"Ada\",\"is_user\":false,\"mes\":\"message {at}\"}}"
        )
        .unwrap();
    }
    let path = fixture
        .data()
        .file(Kind::Chats, &[CARD, "Long.jsonl"])
        .unwrap();
    fixture.data().write(&path, &mut text.as_bytes()).unwrap();

    let (status, body, _) = raw(&fixture, &route(CARD, "Long", "")).await;

    assert_eq!(status, StatusCode::OK);
    let page: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(page["total"], 5000);
    assert_eq!(page["start"], 4900);
    assert_eq!(page["messages"].as_array().unwrap().len(), 100);
    assert_eq!(page["messages"][99]["mes"], "message 4999");
    assert!(
        !body.contains("\"message 4899\""),
        "an older message was sent"
    );
    assert!(
        body.len() * 20 < text.len(),
        "the page is {} bytes",
        body.len()
    );

    let (_, before) = get(fixture.app(), &route(CARD, "Long", "?before=4900&limit=10")).await;
    assert_eq!(before["start"], 4890);
    assert_eq!(before["messages"][9]["mes"], "message 4899");
    assert!(page.get("total_cost").is_none());
}

#[tokio::test]
async fn total_cost_sums_across_all_pages_and_non_active_swipes() {
    let fixture = Fixture::new("chats-total-cost");
    let mut text = r#"{"user_name":"User","character_name":"Ada","chat_metadata":{}}"#.to_owned();
    write!(
        text,
        "\n{{\"name\":\"Ada\",\"is_user\":false,\"mes\":\"old\",\"extra\":{{\"usage\":{{\"prompt\":10,\"cached\":0,\"completion\":5,\"cost\":0.015}}}}}}"
    )
    .unwrap();
    for at in 1..105 {
        write!(
            text,
            "\n{{\"name\":\"Ada\",\"is_user\":false,\"mes\":\"m {at}\"}}"
        )
        .unwrap();
    }
    write!(
        text,
        "\n{{\"name\":\"Ada\",\"is_user\":false,\"mes\":\"latest\",\"swipe_id\":1,\"swipes\":[\"first\",\"latest\"],\"extra\":{{\"usage\":{{\"prompt\":20,\"cached\":0,\"completion\":5,\"cost\":0.025}}}},\"swipe_info\":[{{\"extra\":{{\"usage\":{{\"prompt\":15,\"cached\":0,\"completion\":5,\"cost\":0.010}}}}}},{{\"extra\":{{\"usage\":{{\"prompt\":20,\"cached\":0,\"completion\":5,\"cost\":0.025}}}}}}]}}"
    )
    .unwrap();
    let path = fixture
        .data()
        .file(Kind::Chats, &[CARD, "Priced.jsonl"])
        .unwrap();
    fixture.data().write(&path, &mut text.as_bytes()).unwrap();

    let (status, page) = get(fixture.app(), &route(CARD, "Priced", "?limit=10")).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["messages"].as_array().unwrap().len(), 10);
    let total = page["total_cost"].as_f64().expect("total_cost present");
    assert!((total - 0.050).abs() < 1e-9, "got {total}");
}

#[tokio::test]
async fn renames_a_chat_at_its_revision_and_refuses_a_stale_one() {
    let fixture = Fixture::new("chats-rename");
    bea(&fixture);
    let (name, revision) = start(&fixture, BEA, json!({"name": "Old"})).await;

    let (status, body) = put(
        fixture.app(),
        &route(BEA, &name, "/name"),
        json!({"name": "New", "revision": "0000"}),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["error"]["code"], "conflict");
    assert_eq!(
        get(fixture.app(), &route(BEA, "Old", "")).await.0,
        StatusCode::OK
    );

    let (status, body) = put(
        fixture.app(),
        &route(BEA, &name, "/name"),
        json!({"name": "New", "revision": revision}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, json!({"name": "New", "revision": revision}));
    assert_eq!(
        get(fixture.app(), &route(BEA, "New", "")).await.0,
        StatusCode::OK
    );
}

#[tokio::test]
async fn deletes_a_chat_at_its_revision_and_refuses_a_stale_one() {
    let fixture = Fixture::new("chats-delete");
    bea(&fixture);
    let (name, revision) = start(&fixture, BEA, json!({})).await;

    let (status, _) = delete(fixture.app(), &route(BEA, &name, "?revision=0000")).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        get(fixture.app(), &route(BEA, &name, "")).await.0,
        StatusCode::OK
    );

    let (status, _) = delete(
        fixture.app(),
        &route(BEA, &name, &format!("?revision={revision}")),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        get(fixture.app(), &route(BEA, &name, "")).await.0,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn exports_a_chat_as_text_or_as_the_file_itself() {
    let fixture = Fixture::new("chats-export");
    bea(&fixture);
    let (name, _) = start(&fixture, BEA, json!({"greeting": 1})).await;

    let (status, text, kind) = raw(&fixture, &route(BEA, &name, "/export")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(text, "Bea: Hi there.\n\n");
    assert!(kind.unwrap().starts_with("text/plain"));

    let (status, file, _) = raw(&fixture, &route(BEA, &name, "/export?format=jsonl")).await;
    assert_eq!(status, StatusCode::OK);
    let path = fixture
        .data()
        .file(Kind::Chats, &[BEA, &format!("{name}.jsonl")])
        .unwrap();
    assert_eq!(file, fixture.text(&path));
    assert_eq!(Chat::parse(&file).len(), 1);
}

/// Plain text has no lone surrogate. SillyTavern's text export writes U+FFFD
/// for one, which is what Node's UTF-8 encoder gives it.
#[tokio::test]
async fn a_text_export_writes_a_lone_surrogate_as_the_replacement_character() {
    let fixture = Fixture::new("chats-export-surrogate");

    let (status, text, _) = raw(&fixture, &route(CARD, CHAT_NAME, "/export")).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(text, "Ada: half a face: \u{FFFD}\n\n");
}

/// A name holds what no file name can. The answer names the chat as the file
/// is named, which is what the list and every other route name it by.
#[tokio::test]
async fn a_new_chat_is_answered_by_the_name_its_file_took() {
    let fixture = Fixture::new("chats-start-safe-name");
    bea(&fixture);

    let (name, _) = start(&fixture, BEA, json!({"name": "First: evening?"})).await;

    assert_eq!(name, "First evening");
    let (_, listed) = get(fixture.app(), &format!("/api/characters/{BEA}/chats")).await;
    assert_eq!(listed[0]["name"], name);
}

/// A line that is no JSON object still takes its place among the messages, so
/// a hit's index is the one the message routes take.
#[tokio::test]
async fn a_search_hit_counts_messages_as_the_message_routes_do() {
    let fixture = Fixture::new("chats-search-places");
    let text = concat!(
        r#"{"user_name":"User","character_name":"Ada","chat_metadata":{}}"#,
        "\n[1]\n",
        r#"{"name":"Ada","is_user":false,"mes":"needle"}"#,
    );
    let path = fixture
        .data()
        .file(Kind::Chats, &[CARD, "Odd.jsonl"])
        .unwrap();
    fixture.data().write(&path, &mut text.as_bytes()).unwrap();

    let (_, found) = get(fixture.app(), "/api/chats/search?q=needle").await;

    assert_eq!(found[0]["message"], 1);
    let (_, page) = get(fixture.app(), &route(CARD, "Odd", "")).await;
    assert_eq!(page["messages"][1]["mes"], "needle");
}
