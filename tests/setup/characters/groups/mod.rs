mod greeting;
mod messages;
mod note;
mod quick_replies;
mod reply;
mod rounds;
mod tools;

use axum::Router;
use axum::http::StatusCode;
use serde_json::{Value, json};
use taverne::api::app::document;
use taverne::format::card::Card;
use taverne::store::characters::Characters;
use taverne::store::data_dir::Kind;

use crate::{CARD, CHAT_NAME, Fixture, ask, delete, get, named, put};

async fn post(app: Router, path: &str, sent: Value) -> (StatusCode, Value) {
    ask(app, "POST", path, Some(sent)).await
}

/// Cards for a group's members: Bea, who has one greeting, and Cleo, who has
/// a first message and two alternates. The fixture's own card has no greeting
/// at all, so a group that holds it shows what a member with nothing to say
/// leaves behind.
fn members(fixture: &Fixture) {
    let characters = Characters::new(fixture.data());
    for (name, first, alternates) in [
        (
            "Bea",
            "Hello, {{user}}. I am {{char}} of {{group}}.",
            Vec::new(),
        ),
        (
            "Cleo",
            "  Morning.  ",
            vec!["Evening.".to_owned(), "Hi.".to_owned()],
        ),
    ] {
        let card = Card {
            name: name.to_owned(),
            first_mes: first.to_owned(),
            alternate_greetings: alternates,
            ..Card::default()
        };
        characters.create(&card, None).expect("the card is written");
    }
}

/// A fixture with the member cards and one group over them, and that group's
/// id.
async fn with_group(label: &str) -> (Fixture, String) {
    let fixture = Fixture::new(label);
    members(&fixture);
    let (status, body) = post(
        fixture.app(),
        "/api/groups",
        json!({
            "name": "The hall",
            "members": ["Bea.png", "Cleo.png", format!("{CARD}.png")],
            "activation_strategy": "list",
            "generation_mode": "append_disabled",
            "disabled_members": [format!("{CARD}.png")],
            "fav": true,
        }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let id = body["id"].as_str().expect("an id").to_owned();
    (fixture, id)
}

/// Starts a chat in the group and answers its name and revision.
async fn start(fixture: &Fixture, id: &str) -> (String, String) {
    let (status, body) = post(
        fixture.app(),
        &format!("/api/groups/{id}/chats"),
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    (
        body["name"].as_str().expect("a name").to_owned(),
        body["revision"].as_str().expect("a revision").to_owned(),
    )
}

#[tokio::test]
async fn creates_a_group_in_the_shape_sillytavern_writes() {
    let (fixture, id) = with_group("groups-create").await;

    let (status, body) = get(fixture.app(), &format!("/api/groups/{id}")).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["id"], id);
    assert_eq!(body["name"], "The hall");
    assert_eq!(body["members"], json!(["Bea.png", "Cleo.png", "Ada.png"]));
    assert_eq!(body["activation_strategy"], 1);
    assert_eq!(body["generation_mode"], 2);
    assert_eq!(body["disabled_members"], json!(["Ada.png"]));
    assert_eq!(body["fav"], true);
    assert_eq!(body["allow_self_responses"], false);
    assert_eq!(body["auto_mode_delay"], 5);
    assert_eq!(body["chat_id"], id, "a new group opens on a chat of its id");
    assert_eq!(body["chats"], json!([id]));
    assert!(
        named(&fixture.data(), Kind::Groups, &format!("{id}.json")).is_file(),
        "the group has no file"
    );
}

#[tokio::test]
async fn refuses_a_strategy_or_a_mode_it_does_not_know() {
    let fixture = Fixture::new("groups-create-bad");

    let (status, body) = post(
        fixture.app(),
        "/api/groups",
        json!({"activation_strategy": "whoever"}),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "bad_request");
}

#[tokio::test]
async fn lists_the_groups_with_what_their_chats_add_up_to() {
    let (fixture, id) = with_group("groups-list").await;
    start(&fixture, &id).await;

    let (status, body) = get(fixture.app(), "/api/groups").await;

    assert_eq!(status, StatusCode::OK);
    let listed = body.as_array().expect("a list");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0]["id"], id);
    assert!(listed[0]["create_date"].is_string());
    assert!(listed[0]["date_added"].as_f64() > Some(0.0));
    assert!(
        listed[0]["chat_size"].as_u64() > Some(0),
        "the started chat added no bytes: {body}"
    );
    assert!(listed[0]["date_last_chat"].as_f64() > Some(0.0));
}

#[tokio::test]
async fn answers_not_found_for_a_group_that_is_not_there() {
    let fixture = Fixture::new("groups-missing");

    let (read, body) = get(fixture.app(), "/api/groups/404").await;
    let (chats, _) = get(fixture.app(), "/api/groups/404/chats").await;
    let (started, _) = post(fixture.app(), "/api/groups/404/chats", Value::Null).await;
    let (gone, _) = delete(fixture.app(), "/api/groups/404").await;

    assert_eq!(read, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "not_found");
    assert_eq!(chats, StatusCode::NOT_FOUND);
    assert_eq!(started, StatusCode::NOT_FOUND);
    assert_eq!(gone, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn writes_a_whole_group_over_the_one_that_is_there() {
    let (fixture, id) = with_group("groups-edit").await;
    let (_, held) = get(fixture.app(), &format!("/api/groups/{id}")).await;
    let mut sent = held.as_object().expect("an object").clone();
    sent.insert("name".to_owned(), "The other hall".into());
    sent.insert("x-own".to_owned(), json!({"kept": true}));
    sent.shift_remove("fav");

    let (status, body) = put(
        fixture.app(),
        &format!("/api/groups/{id}"),
        Value::Object(sent),
    )
    .await;

    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, stored) = get(fixture.app(), &format!("/api/groups/{id}")).await;
    assert_eq!(stored["name"], "The other hall");
    assert_eq!(stored["x-own"], json!({"kept": true}));
    assert_eq!(
        stored.get("fav"),
        None,
        "a key the body left out stayed in the file"
    );
    assert_eq!(stored["members"], json!(["Bea.png", "Cleo.png", "Ada.png"]));
}

#[tokio::test]
async fn refuses_a_group_whose_id_is_not_the_one_in_the_path() {
    let (fixture, id) = with_group("groups-edit-id").await;
    let (_, held) = get(fixture.app(), &format!("/api/groups/{id}")).await;
    let mut other = held.as_object().expect("an object").clone();
    other.insert("id".to_owned(), "999".into());
    let mut none = held.as_object().expect("an object").clone();
    none.shift_remove("id");

    let (moved, body) = put(
        fixture.app(),
        &format!("/api/groups/{id}"),
        Value::Object(other),
    )
    .await;
    let (nameless, _) = put(
        fixture.app(),
        &format!("/api/groups/{id}"),
        Value::Object(none),
    )
    .await;
    let (missing, _) = put(fixture.app(), "/api/groups/404", held).await;

    assert_eq!(moved, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "bad_request");
    assert_eq!(nameless, StatusCode::BAD_REQUEST);
    assert_eq!(missing, StatusCode::NOT_FOUND);
    assert!(
        !named(&fixture.data(), Kind::Groups, "999.json").exists(),
        "a group was written under the id its body named"
    );
}

#[tokio::test]
async fn starts_a_chat_on_a_greeting_from_every_member_that_has_one() {
    let (fixture, id) = with_group("groups-start").await;

    let (chat, revision) = start(&fixture, &id).await;

    assert!(!revision.is_empty());
    let (status, page) = get(
        fixture.app(),
        &format!("/api/groups/{id}/chats/{chat}?limit=10"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(
        page["revision"], revision,
        "the chat moved after it was written"
    );
    assert_eq!(page["header"]["user_name"], "unused");
    assert_eq!(page["header"]["character_name"], "unused");
    assert!(
        page["header"]["chat_metadata"]["integrity"].is_string(),
        "the header names no integrity: {page}"
    );
    let messages = page["messages"].as_array().expect("the messages");
    assert_eq!(
        messages.len(),
        2,
        "a member with no greeting spoke, or one with a greeting did not: {page}"
    );
    assert_eq!(messages[0]["name"], "Bea");
    assert_eq!(
        messages[0]["mes"],
        "Hello, Ada Lovelace. I am Bea of Bea, Cleo, Ada."
    );
    assert_eq!(messages[0]["is_user"], false);
    assert_eq!(messages[0]["is_system"], false);
    assert_eq!(messages[0]["original_avatar"], "Bea.png");
    assert_eq!(
        messages[0]["force_avatar"],
        "/thumbnail?type=avatar&file=Bea.png"
    );
    assert!(messages[0]["send_date"].is_string());
    assert_eq!(messages[1]["name"], "Cleo");
    assert_eq!(messages[1]["original_avatar"], "Cleo.png");
    assert!(
        ["Morning.", "Evening.", "Hi."].contains(&messages[1]["mes"].as_str().expect("a text")),
        "Cleo opened on no greeting of hers: {}",
        messages[1]["mes"]
    );
}

#[tokio::test]
async fn the_started_chat_becomes_the_one_the_group_is_on() {
    let (fixture, id) = with_group("groups-start-current").await;

    let (chat, _) = start(&fixture, &id).await;

    let (status, listed) = get(fixture.app(), &format!("/api/groups/{id}/chats")).await;
    assert_eq!(status, StatusCode::OK);
    let chats = listed.as_array().expect("a list");
    assert_eq!(chats.len(), 2, "{listed}");
    assert_eq!(chats[0]["name"], id);
    assert_eq!(chats[0]["current"], false);
    assert_eq!(
        chats[0]["summary"],
        Value::Null,
        "a chat no save wrote carries a summary"
    );
    let (unwritten, refused) = get(fixture.app(), &format!("/api/groups/{id}/chats/{id}")).await;
    assert_eq!(
        unwritten,
        StatusCode::NOT_FOUND,
        "reading a chat no save wrote: {refused}"
    );
    assert_eq!(refused["error"]["code"], "not_found");
    assert_eq!(chats[1]["name"], chat);
    assert_eq!(chats[1]["current"], true);
    assert_eq!(chats[1]["summary"]["messages"], 2);
    assert_eq!(chats[1]["summary"]["name"], chat);
    assert!(chats[1]["summary"]["size"].is_string());
    assert!(
        ["Morning.", "Evening.", "Hi."].contains(
            &chats[1]["summary"]["last_message"]
                .as_str()
                .expect("a text")
        ),
        "the summary's last message is no greeting of Cleo's: {listed}"
    );
}

#[tokio::test]
async fn reads_no_chat_of_another_group() {
    let (fixture, id) = with_group("groups-fence").await;
    let (chat, _) = start(&fixture, &id).await;
    let (status, other) = post(fixture.app(), "/api/groups", json!({"name": "Elsewhere"})).await;
    assert_eq!(status, StatusCode::CREATED);
    let elsewhere = other["id"].as_str().expect("an id");

    let (status, body) = get(
        fixture.app(),
        &format!("/api/groups/{elsewhere}/chats/{chat}"),
    )
    .await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "not_found");
}

#[tokio::test]
async fn renames_a_chat_and_the_group_follows_it() {
    let (fixture, id) = with_group("groups-rename").await;
    let (chat, _) = start(&fixture, &id).await;

    let (status, body) = put(
        fixture.app(),
        &format!("/api/groups/{id}/chats/{chat}/name"),
        json!({"name": "The first evening"}),
    )
    .await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["name"], "The first evening");
    assert!(!body["revision"].as_str().expect("a revision").is_empty());
    let (_, held) = get(fixture.app(), &format!("/api/groups/{id}")).await;
    assert_eq!(held["chat_id"], "The first evening");
    assert_eq!(held["chats"], json!([id, "The first evening"]));
    let (page, _) = get(
        fixture.app(),
        &format!("/api/groups/{id}/chats/The%20first%20evening"),
    )
    .await;
    assert_eq!(page, StatusCode::OK);
    let (gone, _) = get(fixture.app(), &format!("/api/groups/{id}/chats/{chat}")).await;
    assert_eq!(gone, StatusCode::NOT_FOUND, "the old name still reads");
}

#[tokio::test]
async fn refuses_a_rename_to_a_name_that_is_taken() {
    let (fixture, id) = with_group("groups-rename-taken").await;
    let (first, _) = start(&fixture, &id).await;
    let (second, _) = start(&fixture, &id).await;

    let (status, body) = put(
        fixture.app(),
        &format!("/api/groups/{id}/chats/{second}/name"),
        json!({"name": first}),
    )
    .await;
    let (missing, _) = put(
        fixture.app(),
        &format!("/api/groups/{id}/chats/nowhere/name"),
        json!({"name": "Anything"}),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["error"]["code"], "bad_request");
    assert_eq!(missing, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn puts_the_group_on_the_chat_that_is_opened() {
    let (fixture, id) = with_group("groups-open").await;
    let (first, _) = start(&fixture, &id).await;
    start(&fixture, &id).await;

    let (status, body) = put(
        fixture.app(),
        &format!("/api/groups/{id}/chats/{first}/current"),
        Value::Null,
    )
    .await;

    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (_, held) = get(fixture.app(), &format!("/api/groups/{id}")).await;
    assert_eq!(held["chat_id"], first);
    assert!(held["date_last_chat"].as_i64() > Some(0));
    let (missing, _) = put(
        fixture.app(),
        &format!("/api/groups/{id}/chats/nowhere/current"),
        Value::Null,
    )
    .await;
    assert_eq!(missing, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn deletes_a_chat_and_moves_the_group_off_it() {
    let (fixture, id) = with_group("groups-delete-chat").await;
    let (first, _) = start(&fixture, &id).await;
    let (second, _) = start(&fixture, &id).await;

    let (status, body) = delete(fixture.app(), &format!("/api/groups/{id}/chats/{second}")).await;

    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (_, held) = get(fixture.app(), &format!("/api/groups/{id}")).await;
    assert_eq!(held["chats"], json!([id, first]));
    assert_eq!(held["chat_id"], first);
    assert!(
        !named(
            &fixture.data(),
            Kind::GroupChats,
            &format!("{second}.jsonl")
        )
        .exists(),
        "the chat file outlived the delete"
    );
    let (again, _) = delete(fixture.app(), &format!("/api/groups/{id}/chats/{second}")).await;
    assert_eq!(again, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn deletes_a_group_with_its_chats_and_forgets_its_tags() {
    let (fixture, id) = with_group("groups-delete").await;
    let (chat, _) = start(&fixture, &id).await;
    let (status, tag) = post(fixture.app(), "/api/tags", json!({"name": "Halls"})).await;
    assert_eq!(status, StatusCode::CREATED, "{tag}");
    let tag = tag["id"].as_str().expect("a tag id").to_owned();
    let (assigned, _) = post(
        fixture.app(),
        &format!("/api/tags/{tag}/assign"),
        json!({"groups": [id]}),
    )
    .await;
    assert_eq!(assigned, StatusCode::OK);
    assert!(
        fixture.settings()["tag_map"][&id].is_array(),
        "the group carries no tag to forget"
    );

    let (status, body) = delete(fixture.app(), &format!("/api/groups/{id}")).await;

    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    assert!(!named(&fixture.data(), Kind::Groups, &format!("{id}.json")).exists());
    assert!(
        !named(&fixture.data(), Kind::GroupChats, &format!("{chat}.jsonl")).exists(),
        "the group's chat outlived it"
    );
    assert_eq!(
        fixture.settings()["tag_map"].get(&id),
        None,
        "the group's tags outlived it"
    );
    assert!(
        !fixture.settings()["tags"]
            .as_array()
            .expect("the tags")
            .is_empty(),
        "the tag itself went with the group"
    );
    let (_, listed) = get(fixture.app(), "/api/groups").await;
    assert_eq!(listed, json!([]));
}

#[tokio::test]
async fn turns_a_characters_chat_into_a_group_chat() {
    let fixture = Fixture::new("groups-convert");
    let chat = CHAT_NAME.replace(' ', "%20");

    let (status, body) = post(
        fixture.app(),
        &format!("/api/characters/{CARD}/chats/{chat}/group"),
        Value::Null,
    )
    .await;

    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["name"], format!("Group: {CARD}"));
    assert_eq!(body["members"], json!([format!("{CARD}.png")]));
    let id = body["id"].as_str().expect("an id");
    let copied = body["chat_id"].as_str().expect("a chat");
    assert_eq!(body["chats"], json!([copied]));
    let (page, read, _) =
        crate::chats::raw(&fixture, &format!("/api/groups/{id}/chats/{copied}")).await;
    assert_eq!(page, StatusCode::OK, "{read}");
    assert!(read.contains(r#""user_name":"unused""#), "{read}");
    assert!(read.contains(&format!(r#""name":"{CARD}""#)), "{read}");
    assert!(
        read.contains(&format!(r#""original_avatar":"{CARD}.png""#)),
        "{read}"
    );
    assert!(
        read.contains(r"half a face: \ud83d"),
        "the lone surrogate SillyTavern wrote did not come back as it wrote it: {read}"
    );
    assert!(
        fixture.chat().is_file(),
        "the character's own chat went with the conversion"
    );
}

#[tokio::test]
async fn answers_not_found_when_there_is_nothing_to_convert() {
    let fixture = Fixture::new("groups-convert-missing");

    let (card, _) = post(
        fixture.app(),
        "/api/characters/Nobody/chats/Whenever/group",
        Value::Null,
    )
    .await;
    let (chat, body) = post(
        fixture.app(),
        &format!("/api/characters/{CARD}/chats/Whenever/group"),
        Value::Null,
    )
    .await;

    assert_eq!(card, StatusCode::NOT_FOUND);
    assert_eq!(chat, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "not_found");
}

#[test]
fn the_document_describes_every_group_route() {
    let api: Value = serde_json::from_str(document()).expect("JSON");
    let paths = &api["paths"];

    for (path, method, operation) in [
        ("/api/groups", "get", "listGroups"),
        ("/api/groups", "post", "createGroup"),
        ("/api/groups/{group}", "get", "getGroup"),
        ("/api/groups/{group}", "put", "saveGroup"),
        ("/api/groups/{group}", "delete", "deleteGroup"),
        ("/api/groups/{group}/chats", "get", "listGroupChats"),
        ("/api/groups/{group}/chats", "post", "startGroupChat"),
        ("/api/groups/{group}/chats/{chat}", "get", "readGroupChat"),
        (
            "/api/groups/{group}/chats/{chat}",
            "delete",
            "deleteGroupChat",
        ),
        (
            "/api/groups/{group}/chats/{chat}/current",
            "put",
            "openGroupChat",
        ),
        (
            "/api/groups/{group}/chats/{chat}/name",
            "put",
            "renameGroupChat",
        ),
        (
            "/api/characters/{card}/chats/{chat}/group",
            "post",
            "convertChatToGroup",
        ),
    ] {
        let found = &paths[path][method];
        assert!(found.is_object(), "{method} {path} is undocumented");
        assert_eq!(found["tags"], json!(["groups"]), "{method} {path}");
        assert_eq!(found["operationId"], operation, "{method} {path}");
    }
    assert_eq!(
        api["components"]["schemas"]["groups.Strategy"]["enum"],
        json!(["natural", "list", "manual", "pooled"])
    );
    assert_eq!(
        api["components"]["schemas"]["groups.Mode"]["enum"],
        json!(["swap", "append", "append_disabled"])
    );
}
