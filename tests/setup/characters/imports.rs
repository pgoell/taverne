use std::fs;
use std::io::{Cursor, Write};

use axum::http::StatusCode;
use serde_json::{Value, json};
use taverne::format::card;
use taverne::store::data_dir::Kind;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use crate::{CARD, Fixture, ask, named};
use crate::{picture, send};

/// A ZIP archive of `files`, each deflated.
pub fn archive(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in files {
        out.start_file(*name, SimpleFileOptions::default())
            .expect("an entry");
        out.write_all(bytes).expect("the entry's bytes");
    }
    out.finish().expect("a finished archive").into_inner()
}

async fn import(fixture: &Fixture, body: Vec<u8>) -> (StatusCode, Value) {
    let (status, _, bytes) = send(
        fixture.app(),
        "POST",
        "/api/characters/import",
        "application/octet-stream",
        body,
    )
    .await;
    (
        status,
        serde_json::from_slice(&bytes).expect("a JSON answer"),
    )
}

fn stored(fixture: &Fixture, stem: &str) -> card::Card {
    let png = fs::read(named(
        &fixture.data(),
        Kind::Characters,
        &format!("{stem}.png"),
    ))
    .expect("the PNG is written");
    card::read(&png).expect("the PNG holds the card")
}

#[tokio::test]
async fn imports_a_v1_json_card_as_sillytavern_converts_it() {
    let fixture = Fixture::new("import-v1");
    let v1 = json!({
        "name": "Ada",
        "description": "Counts.",
        "personality": "exact",
        "first_mes": "Hello.",
        "creator_notes": "Creator's notes go here. Mine.",
        "tags": "math, engines ,",
        "talkativeness": 0,
        "x_lost": true,
    });

    let (status, shown) = import(&fixture, v1.to_string().into_bytes()).await;

    assert_eq!(status, StatusCode::CREATED, "{shown}");
    assert_eq!(shown["stem"], "Ada1", "Ada.png is taken by the fixture");
    let card = stored(&fixture, "Ada1");
    assert_eq!(card.description, "Counts.");
    assert_eq!(card.personality, "exact");
    assert_eq!(card.creator_notes, " Mine.");
    assert_eq!(card.unknown["creatorcomment"], " Mine.");
    assert_eq!(card.tags, ["math", "engines"]);
    assert!((card.extensions.talkativeness - 0.5).abs() < f64::EPSILON);
    assert!(
        !card.unknown.contains_key("x_lost"),
        "a V1 import keeps only what SillyTavern copies"
    );
    assert!(card.unknown["create_date"].is_string());
    let settings = fixture.settings();
    let ids = settings["tag_map"]["Ada1.png"]
        .as_array()
        .expect("the card's tags");
    let names: Vec<&str> = ids
        .iter()
        .map(|id| {
            let tag = settings["tags"]
                .as_array()
                .expect("the tag list")
                .iter()
                .find(|tag| tag["id"] == *id)
                .expect("a tag of the list");
            tag["name"].as_str().expect("a name")
        })
        .collect();
    assert_eq!(names, ["math", "engines"]);
}

#[tokio::test]
async fn imports_a_tagged_card_when_the_settings_cannot_be_read() {
    let fixture = Fixture::new("import-bad-settings");
    let data = fixture.data();
    data.write(&data.settings(), &mut b"{".as_slice())
        .expect("broken settings");
    let tagged = json!({"spec": "chara_card_v2", "data": {"name": "Tam", "tags": ["x"]}});

    let (status, shown) = import(&fixture, tagged.to_string().into_bytes()).await;

    assert_eq!(status, StatusCode::CREATED, "{shown}");
    assert_eq!(stored(&fixture, "Tam").tags, ["x"]);
}

#[tokio::test]
async fn imports_a_pygmalion_notepad_export() {
    let fixture = Fixture::new("import-gradio");
    let gradio = json!({
        "char_name": "Bo",
        "char_persona": "A dog.",
        "char_greeting": "Woof.",
        "world_scenario": "A yard.",
        "example_dialogue": "<START>",
    });

    let (status, _) = import(&fixture, gradio.to_string().into_bytes()).await;

    assert_eq!(status, StatusCode::CREATED);
    let card = stored(&fixture, "Bo");
    assert_eq!(
        (card.description.as_str(), card.first_mes.as_str()),
        ("A dog.", "Woof.")
    );
    assert_eq!(
        (card.scenario.as_str(), card.mes_example.as_str()),
        ("A yard.", "<START>")
    );
}

#[tokio::test]
async fn imports_v2_and_v3_json_cards_without_the_users_own_fields() {
    let fixture = Fixture::new("import-v2-v3");
    for (spec, name) in [("chara_card_v2", "Two"), ("chara_card_v3", "Three")] {
        let raw = json!({
            "spec": spec,
            "fav": true,
            "chat": "Someone - 2020",
            "x_tool": 1,
            "data": {
                "name": name,
                "system_prompt": "Be kind.",
                "group_only_greetings": ["Hi all."],
                "extensions": {"fav": true, "x_ext": "kept"},
            },
        });

        let (status, _) = import(&fixture, raw.to_string().into_bytes()).await;

        assert_eq!(status, StatusCode::CREATED);
        let card = stored(&fixture, name);
        assert_eq!(card.system_prompt, "Be kind.");
        assert!(!card.extensions.fav);
        assert_eq!(card.unknown["x_tool"], 1);
        assert_eq!(
            card.unknown_data["group_only_greetings"],
            json!(["Hi all."])
        );
        assert_eq!(card.extensions.unknown["x_ext"], "kept");
        assert_ne!(card.unknown["chat"], "Someone - 2020");
    }
}

fn charx() -> Vec<u8> {
    let card = json!({
        "spec": "chara_card_v3",
        "spec_version": "3.0",
        "data": {
            "name": "Iris",
            "description": "Paints.",
            "extensions": {"fav": true},
            "assets": [
                {"type": "icon", "uri": "embeded://assets/icon/main.png", "name": "main", "ext": "png"},
                {"type": "emotion", "uri": "embeded://assets/emotion/Joy.png", "name": "Joy Full.png", "ext": "png"},
                {"type": "background", "uri": "__asset:assets/bg/Room.png", "name": "Room", "ext": ""},
                {"type": "other", "uri": "embedded://assets/other/sketch.jpg", "name": "", "ext": "jpg"},
                {"type": "x-risu-asset", "uri": "ccdefault:", "name": "skipped", "ext": "png"},
            ],
        },
    });
    archive(&[
        ("card.json", card.to_string().as_bytes()),
        ("assets/icon/main.png", &picture(16, 16, [200, 10, 10])),
        ("assets/emotion/Joy.png", b"joy"),
        ("assets/bg/Room.png", b"room"),
        ("assets/other/sketch.jpg", b"sketch"),
    ])
}

#[tokio::test]
async fn imports_a_charx_archive_with_its_icon_and_assets() {
    let fixture = Fixture::new("import-charx");

    let (status, shown) = import(&fixture, charx()).await;

    assert_eq!(status, StatusCode::CREATED, "{shown}");
    let card = stored(&fixture, "Iris");
    assert_eq!(card.description, "Paints.");
    assert!(!card.extensions.fav);
    let png = fs::read(named(&fixture.data(), Kind::Characters, "Iris.png")).expect("the PNG");
    let icon = image::load_from_memory(&png).expect("a picture").to_rgb8();
    assert_eq!(
        icon.get_pixel(0, 0).0,
        [200, 10, 10],
        "the main icon is the picture"
    );
    let data = fixture.data();
    let file = |kind, names: &[&str]| fs::read(data.file(kind, names).expect("a path"));
    assert_eq!(
        file(Kind::Characters, &["Iris", "joy-full.png"]).expect("a sprite"),
        b"joy"
    );
    assert_eq!(
        file(Kind::Characters, &["Iris", "backgrounds", "room.png"]).expect("a background"),
        b"room"
    );
    assert_eq!(
        file(Kind::UserImages, &["Iris", "misc-3.jpg"]).expect("a gallery picture"),
        b"sketch"
    );
}

fn byaf() -> Vec<u8> {
    let manifest = json!({
        "schemaVersion": 1,
        "characters": ["characters/c1/character.json"],
        "scenarios": ["scenarios/s1.json", "scenarios/s2.json"],
        "author": {"name": "Alex", "backyardURL": "https://backyard.ai/hub/alex"},
    });
    let character = json!({
        "name": "Mira",
        "displayName": "Mira the Bold",
        "persona": "{character} guards {user}.",
        "isNSFW": true,
        "loreItems": [{"key": "sword, shield", "value": "{character}'s sword."}],
        "images": [
            {"path": "images/main.png", "label": ""},
            {"path": "images/smile.png", "label": "smile"},
        ],
    });
    let gate = json!({
        "title": "Gate",
        "narrative": "At {user}'s gate.",
        "formattingInstructions": "Be {character}.",
        "firstMessages": [{"text": "Halt, {user}!"}],
        "exampleMessages": [{"text": "#{user}: hi\n#{character}: halt"}],
        "backgroundImage": "backgrounds/gate.png",
        "messages": [
            {"type": "human", "text": "Let me in.", "createdAt": "2024-01-01T00:00:00.000Z"},
            {"type": "ai", "outputs": [
                {"text": "No.", "createdAt": "2024-01-01T00:00:01.000Z", "activeTimestamp": "2024-01-01T00:00:01.000Z"},
                {"text": "Never.", "createdAt": "2024-01-01T00:00:02.000Z", "activeTimestamp": "2024-01-01T00:00:03.000Z"},
            ]},
        ],
    });
    let tavern = json!({
        "title": "Tavern",
        "firstMessages": [{"text": "A drink, {user}?"}],
        "backgroundImage": "backgrounds/gate.png",
        "messages": [],
    });
    archive(&[
        ("manifest.json", manifest.to_string().as_bytes()),
        (
            "characters/c1/character.json",
            character.to_string().as_bytes(),
        ),
        ("characters/c1/images/main.png", &picture(8, 8, [1, 2, 3])),
        ("characters/c1/images/smile.png", b"smile"),
        ("scenarios/s1.json", gate.to_string().as_bytes()),
        ("scenarios/s2.json", tavern.to_string().as_bytes()),
        ("backgrounds/gate.png", b"gate"),
    ])
}

#[tokio::test]
async fn imports_a_byaf_archive_as_sillytavern_converts_it() {
    let fixture = Fixture::new("import-byaf");

    let (status, shown) = import(&fixture, byaf()).await;

    assert_eq!(status, StatusCode::CREATED, "{shown}");
    let card = stored(&fixture, "Mira");
    assert_eq!(card.description, "{{char}} guards {{user}}.");
    assert_eq!(card.scenario, "At {{user}}'s gate.");
    assert_eq!(card.first_mes, "Halt, {{user}}!");
    assert_eq!(card.mes_example, "<START>\n{{user}}: hi\n{{char}}: halt");
    assert_eq!(card.system_prompt, "Be {{char}}.");
    assert_eq!(card.creator_notes, "https://backyard.ai/hub/alex");
    assert_eq!(card.alternate_greetings, ["A drink, {{user}}?"]);
    assert_eq!(card.tags, ["nsfw"]);
    assert_eq!(card.creator, "Alex");
    assert_eq!(card.extensions.unknown["display_name"], "Mira the Bold");
    assert_eq!(
        card.character_book,
        Some(json!({"entries": [{
            "keys": ["sword", "shield"],
            "content": "{{char}}'s sword.",
            "extensions": {},
            "enabled": true,
            "insertion_order": 0,
        }], "extensions": {}}))
    );
    let data = fixture.data();
    let smile = data
        .file(Kind::Characters, &["Mira", "smile (1).png"])
        .expect("a path");
    assert_eq!(fs::read(smile).expect("the other picture"), b"smile");
    let gate = data
        .file(Kind::UserImages, &["Mira", "Mira_bg (1).png"])
        .expect("a path");
    assert_eq!(fs::read(gate).expect("the background, once"), b"gate");
    assert_byaf_chats(&fixture, &card);
}

fn assert_byaf_chats(fixture: &Fixture, card: &card::Card) {
    let chats = fixture.data().chats("Mira").expect("the chats");
    assert_eq!(chats.len(), 2, "one chat per scenario");
    let chat = card.unknown["chat"]
        .as_str()
        .expect("the card names its chat");
    assert!(
        chat.starts_with("Gate - ") && chat.ends_with(" imported"),
        "{chat}"
    );
    let text = fixture.text(
        &fixture
            .data()
            .file(Kind::Chats, &["Mira", &format!("{chat}.jsonl")])
            .expect("a path"),
    );
    let lines: Vec<Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).expect("a JSON line"))
        .collect();
    assert_eq!(
        lines[0]["chat_metadata"]["custom_background"],
        "url(\"/user/images/Mira/Mira_bg%20(1).png\")"
    );
    assert_eq!(
        lines[1],
        json!({"name": "Mira", "is_user": false, "send_date": "2024-01-01T00:00:00.000Z", "mes": "Halt, {user}!"})
    );
    assert_eq!(
        lines[2],
        json!({"name": "User", "is_user": true, "send_date": null, "mes": "Let me in."})
    );
    assert_eq!(lines[3]["mes"], "Never.");
    assert_eq!(lines[3]["swipes"], json!(["No.", "Never."]));
    assert_eq!(lines[3]["swipe_id"], 1);
}

#[tokio::test]
async fn refuses_an_archive_that_unpacks_outside_its_folder() {
    let fixture = Fixture::new("import-outside");
    let card = json!({"spec": "chara_card_v3", "data": {"name": "Eve"}});
    let climbing = archive(&[
        ("card.json", card.to_string().as_bytes()),
        ("../../escape.png", b"out"),
    ]);
    let pointing = json!({"spec": "chara_card_v3", "data": {"name": "Eve", "assets": [
        {"type": "emotion", "uri": "embeded://../../escape.png", "name": "joy", "ext": "png"},
    ]}});
    let pointing = archive(&[("card.json", pointing.to_string().as_bytes())]);

    for body in [climbing, pointing] {
        let (status, answer) = import(&fixture, body).await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(
            answer["error"]["message"]
                .as_str()
                .expect("a reason")
                .contains("outside")
        );
    }
    assert!(!fixture.data().user().join("../escape.png").exists());
    assert!(!named(&fixture.data(), Kind::Characters, "Eve.png").exists());
}

#[tokio::test]
async fn refuses_an_archive_that_unpacks_past_the_limit() {
    let fixture = Fixture::new("import-bomb");
    let large = usize::try_from(card::LARGEST_ENTRY).expect("a size") + 1;
    let bomb = archive(&[("card.json", &vec![b' '; large])]);
    assert!(
        bomb.len() < large / 100,
        "the archive is small and unpacks large"
    );

    let (status, answer) = import(&fixture, bomb).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        answer["error"]["message"]
            .as_str()
            .expect("a reason")
            .contains("past")
    );
}

#[tokio::test]
async fn refuses_a_file_that_is_no_card() {
    let fixture = Fixture::new("import-nothing");

    let (status, _) = import(&fixture, b"plain words".to_vec()).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn exports_the_card_as_json_without_the_users_own_fields() {
    let fixture = Fixture::new("export-json");
    ask(
        fixture.app(),
        "PATCH",
        &format!("/api/characters/{CARD}"),
        Some(json!({"extensions": {"fav": true}})),
    )
    .await;

    let (status, headers, body) = send(
        fixture.app(),
        "GET",
        &format!("/api/characters/{CARD}/export?format=json"),
        "application/octet-stream",
        Vec::new(),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "application/json");
    assert_eq!(
        headers["content-disposition"],
        format!("attachment; filename=\"{CARD}.json\"")
    );
    let text = String::from_utf8(body.to_vec()).expect("text");
    assert!(text.starts_with("{\n    \""), "indented by four spaces");
    let shared: Value = serde_json::from_str(&text).expect("JSON");
    assert_eq!(shared["fav"], false);
    assert_eq!(shared["data"]["extensions"]["fav"], false);
    assert!(shared.get("chat").is_none());
    assert_eq!(shared["spec"], "chara_card_v2");
}

#[tokio::test]
async fn duplicates_a_character_under_the_next_free_name() {
    let fixture = Fixture::new("duplicate");
    let path = format!("/api/characters/{CARD}/duplicate");

    let (first, made) = ask(fixture.app(), "POST", &path, None).await;
    let (_, again) = ask(fixture.app(), "POST", &path, None).await;
    let (_, from_copy) = ask(
        fixture.app(),
        "POST",
        "/api/characters/Ada_1/duplicate",
        None,
    )
    .await;

    assert_eq!(first, StatusCode::CREATED);
    assert_eq!(made["stem"], "Ada_1");
    assert_eq!(again["stem"], "Ada_2");
    assert_eq!(from_copy["stem"], "Ada_3");
    let data = fixture.data();
    assert_eq!(
        fs::read(named(&data, Kind::Characters, "Ada.png")).expect("the original"),
        fs::read(named(&data, Kind::Characters, "Ada_1.png")).expect("the copy"),
    );
}

#[tokio::test]
async fn saves_the_embedded_lorebook_and_links_the_card_to_it() {
    let fixture = Fixture::new("embedded-world");
    let book = json!({"entries": [
        {"keys": ["tea"], "content": "Tea is hot.", "enabled": true, "insertion_order": 5, "position": "before_char", "comment": "Tea"},
        {"id": 9, "keys": ["cup"], "content": "A cup.", "enabled": false, "extensions": {"position": 4, "depth": 2}},
    ]});
    ask(
        fixture.app(),
        "PATCH",
        &format!("/api/characters/{CARD}"),
        Some(json!({"character_book": book})),
    )
    .await;

    let (status, shown) = ask(
        fixture.app(),
        "POST",
        &format!("/api/characters/{CARD}/world"),
        None,
    )
    .await;

    assert_eq!(status, StatusCode::OK, "{shown}");
    assert_eq!(
        shown["card"]["data"]["extensions"]["world"],
        "Ada's Lorebook"
    );
    let saved: Value = serde_json::from_str(&fixture.text(&named(
        &fixture.data(),
        Kind::Worlds,
        "Ada's Lorebook.json",
    )))
    .expect("JSON");
    let tea = &saved["entries"]["0"];
    assert_eq!(
        (tea["uid"].clone(), tea["key"].clone()),
        (json!(0), json!(["tea"]))
    );
    assert_eq!(
        (tea["order"].clone(), tea["position"].clone()),
        (json!(5), json!(0))
    );
    assert_eq!(
        (tea["disable"].clone(), tea["addMemo"].clone()),
        (json!(false), json!(true))
    );
    assert_eq!(tea["probability"], 100);
    let cup = &saved["entries"]["9"];
    assert_eq!(
        (cup["position"].clone(), cup["depth"].clone()),
        (json!(4), json!(2))
    );
    assert_eq!(
        (cup["disable"].clone(), cup["displayIndex"].clone()),
        (json!(true), json!(1))
    );
    assert_eq!(saved["originalData"]["entries"][0]["id"], 0);
}

#[tokio::test]
async fn refuses_to_save_a_lorebook_the_card_does_not_embed() {
    let fixture = Fixture::new("embedded-world-none");

    let (status, _) = ask(
        fixture.app(),
        "POST",
        &format!("/api/characters/{CARD}/world"),
        None,
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
}
