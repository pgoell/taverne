use std::fs::{self, OpenOptions};

use axum::http::{StatusCode, header};
use serde_json::{Value, json};
use taverne::api::app::document;
use taverne::format::card::{self, Card};
use taverne::store::characters::Characters;
use taverne::store::data_dir::Kind;

use crate::{CARD, Fixture, ask, delete, fetch, get, named, picture, send, size};

mod groups;
mod imports;
mod nickname;
mod portraits;
mod sites;

/// A PNG card another tool wrote: a V3 card with keys taverne does not know,
/// at the top and in `data`, marked as a favourite.
fn foreign_card() -> Vec<u8> {
    let raw = json!({
        "spec": "chara_card_v3",
        "spec_version": "3.0",
        "x_tool": {"made_by": "elsewhere"},
        "data": {
            "name": "Grace",
            "description": "Writes compilers.",
            "tags": ["code"],
            "group_only_greetings": ["Hello, all."],
            "extensions": {"fav": true, "x_ext": 7},
        },
    });
    card::write(&picture(64, 64, [10, 20, 30]), &Card::from_value(&raw)).expect("a card")
}

fn more_cards(fixture: &Fixture) {
    let characters = Characters::new(fixture.data());
    for (name, tags) in [
        ("bob", vec!["Robot", "tin"]),
        ("Cleo", vec!["queen"]),
        ("Dan", vec![]),
    ] {
        let card = Card {
            name: name.to_owned(),
            tags: tags.into_iter().map(str::to_owned).collect(),
            ..Card::default()
        };
        characters.create(&card, None).expect("the card is written");
    }
}

fn stems(body: &Value) -> Vec<&str> {
    body["characters"]
        .as_array()
        .expect("a list")
        .iter()
        .map(|entry| entry["stem"].as_str().expect("a stem"))
        .collect()
}

#[tokio::test]
async fn lists_the_characters_by_name_with_their_tags() {
    let fixture = Fixture::new("characters-list");
    more_cards(&fixture);

    let (status, body) = get(fixture.app(), "/api/characters").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(stems(&body), [CARD, "bob", "Cleo", "Dan"]);
    assert_eq!(body["total"], 4);
    assert_eq!(body["characters"][1]["tags"], json!(["Robot", "tin"]));
    assert!(body["characters"][0]["create_date"].is_string());
    assert!(body["characters"][0]["modified"].as_i64() > Some(0));
    assert!(body["characters"][0]["size"].as_u64() > Some(0));
}

#[tokio::test]
async fn searches_filters_by_tag_sorts_and_pages() {
    let fixture = Fixture::new("characters-filter");
    more_cards(&fixture);

    let (_, searched) = get(fixture.app(), "/api/characters?search=ROB").await;
    let (_, tagged) = get(fixture.app(), "/api/characters?tag=queen").await;
    let (_, paged) = get(
        fixture.app(),
        "/api/characters?sort=name&direction=desc&offset=1&limit=2",
    )
    .await;
    let (status, refused) = get(fixture.app(), "/api/characters?sort=height").await;

    assert_eq!(stems(&searched), ["bob"]);
    assert_eq!(stems(&tagged), ["Cleo"]);
    assert_eq!(stems(&paged), ["Cleo", "bob"]);
    assert_eq!(paged["total"], 4);
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(refused["error"]["code"], "bad_request");
}

#[tokio::test]
async fn the_list_answers_from_the_index_without_opening_a_png() {
    let fixture = Fixture::new("characters-index");
    let app = fixture.app();
    let (_, before) = get(app.clone(), "/api/characters").await;
    let path = named(&fixture.data(), Kind::Characters, &format!("{CARD}.png"));
    let kept = fs::metadata(&path).expect("the card is there");
    let garbage = vec![b'x'; usize::try_from(kept.len()).expect("a size")];
    fs::write(&path, garbage).expect("the card is overwritten");
    OpenOptions::new()
        .write(true)
        .open(&path)
        .and_then(|file| file.set_modified(kept.modified()?))
        .expect("the old time is put back");

    let (status, after) = get(app, "/api/characters").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(after, before, "the list read the PNG it had indexed");
}

#[tokio::test]
async fn reads_one_card_and_answers_not_found_for_a_missing_one() {
    let fixture = Fixture::new("characters-read");

    let (status, body) = get(fixture.app(), &format!("/api/characters/{CARD}")).await;
    let (missing, failure) = get(fixture.app(), "/api/characters/Nobody").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["stem"], CARD);
    assert_eq!(body["card"]["data"]["name"], CARD);
    assert_eq!(body["card"]["spec"], "chara_card_v2");
    assert_eq!(missing, StatusCode::NOT_FOUND);
    assert_eq!(failure["error"]["code"], "not_found");
}

#[tokio::test]
async fn creates_a_character_from_its_fields() {
    let fixture = Fixture::new("characters-create");

    let (status, body) = ask(
        fixture.app(),
        "POST",
        "/api/characters",
        Some(json!({"name": "Hedy", "description": "Hops frequencies."})),
    )
    .await;

    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(body["stem"], "Hedy");
    assert_eq!(body["card"]["data"]["description"], "Hops frequencies.");
    let stored = Characters::new(fixture.data())
        .read("Hedy")
        .expect("it is there");
    assert_eq!(stored.card.description, "Hops frequencies.");
    assert!(stored.card.unknown.contains_key("create_date"));
    let (_, listed) = get(fixture.app(), "/api/characters").await;
    assert_eq!(stems(&listed), [CARD, "Hedy"]);
}

#[tokio::test]
async fn refuses_a_card_that_is_no_object() {
    let fixture = Fixture::new("characters-create-bad");

    let (status, body) = ask(fixture.app(), "POST", "/api/characters", Some(json!([1]))).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "bad_request");
}

#[tokio::test]
async fn imports_a_png_card_with_every_key_it_carries() {
    let fixture = Fixture::new("characters-import");

    let (status, _, body) = send(
        fixture.app(),
        "POST",
        "/api/characters",
        "image/png",
        foreign_card(),
    )
    .await;

    assert_eq!(status, StatusCode::CREATED);
    let shown: Value = serde_json::from_slice(&body).expect("JSON");
    assert_eq!(shown["stem"], "Grace");
    let png = fs::read(named(&fixture.data(), Kind::Characters, "Grace.png")).expect("written");
    let read = card::read(&png).expect("card::read reads the imported card");
    assert_eq!(read.description, "Writes compilers.");
    assert_eq!(read.unknown["x_tool"], json!({"made_by": "elsewhere"}));
    assert_eq!(
        read.unknown_data["group_only_greetings"],
        json!(["Hello, all."])
    );
    assert_eq!(read.extensions.unknown["x_ext"], 7);
    assert!(!read.extensions.fav, "an imported card is no favourite");
}

#[tokio::test]
async fn refuses_an_import_that_holds_no_card() {
    let fixture = Fixture::new("characters-import-bad");

    let (status, _, body) = send(
        fixture.app(),
        "POST",
        "/api/characters",
        "image/png",
        picture(8, 8, [0, 0, 0]),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST, "{body:?}");
}

#[tokio::test]
async fn changes_the_fields_given_and_keeps_the_rest() {
    let fixture = Fixture::new("characters-change");
    let app = fixture.app();
    ask(
        app.clone(),
        "PATCH",
        &format!("/api/characters/{CARD}"),
        Some(json!({"scenario": "A hall.", "extensions": {"x_ext": 1}})),
    )
    .await;

    let (status, body) = ask(
        app,
        "PATCH",
        &format!("/api/characters/{CARD}"),
        Some(json!({"description": "Counts.", "extensions": {"fav": true}})),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["card"]["data"]["description"], "Counts.");
    let stored = Characters::new(fixture.data())
        .read(CARD)
        .expect("it is there");
    assert_eq!(stored.card.description, "Counts.");
    assert_eq!(stored.card.scenario, "A hall.");
    assert!(stored.card.extensions.fav);
    assert_eq!(stored.card.extensions.unknown["x_ext"], 1);
    assert!(stored.card.unknown.contains_key("chat"), "a kept key went");
}

#[tokio::test]
async fn renames_a_character_and_moves_its_chats() {
    let fixture = Fixture::new("characters-rename");

    let (status, body) = ask(
        fixture.app(),
        "POST",
        &format!("/api/characters/{CARD}/rename"),
        Some(json!({"name": "Augusta"})),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["stem"], "Augusta");
    assert_eq!(body["card"]["data"]["name"], "Augusta");
    let data = fixture.data();
    assert!(named(&data, Kind::Characters, "Augusta.png").is_file());
    assert!(!named(&data, Kind::Characters, &format!("{CARD}.png")).exists());
    assert!(named(&data, Kind::Chats, "Augusta").is_dir());
}

#[tokio::test]
async fn deletes_a_character_and_its_chats_only_when_asked() {
    let fixture = Fixture::new("characters-delete");
    more_cards(&fixture);
    let data = fixture.data();

    let (kept, _) = delete(fixture.app(), &format!("/api/characters/{CARD}")).await;
    let (gone, _) = delete(fixture.app(), "/api/characters/bob?chats=true").await;
    let (missing, _) = delete(fixture.app(), "/api/characters/Nobody").await;

    assert_eq!(kept, StatusCode::NO_CONTENT);
    assert_eq!(gone, StatusCode::NO_CONTENT);
    assert_eq!(missing, StatusCode::NOT_FOUND);
    assert!(!named(&data, Kind::Characters, &format!("{CARD}.png")).exists());
    assert!(
        fixture.chat().is_file(),
        "the chats went without being asked"
    );
    assert!(!named(&data, Kind::Chats, "bob").exists());
    let (_, listed) = get(fixture.app(), "/api/characters").await;
    assert_eq!(stems(&listed), ["Cleo", "Dan"]);
}

#[tokio::test]
async fn a_deleted_character_leaves_no_thumbnail_behind() {
    let fixture = Fixture::new("characters-delete-thumbnail");
    let kept = named(
        &fixture.data(),
        Kind::ThumbnailsAvatar,
        &format!("{CARD}.png"),
    );
    fetch(fixture.app(), &format!("/api/characters/{CARD}/thumbnail")).await;
    assert!(kept.is_file(), "no thumbnail was kept");

    delete(fixture.app(), &format!("/api/characters/{CARD}")).await;

    assert!(!kept.exists());
}

#[tokio::test]
async fn serves_and_replaces_the_picture() {
    let fixture = Fixture::new("characters-picture");
    let path = format!("/api/characters/{CARD}/picture");
    let new = picture(300, 200, [200, 0, 0]);

    let (replaced, _, _) = send(fixture.app(), "PUT", &path, "image/png", new).await;
    let (status, headers, png) = fetch(fixture.app(), &path).await;
    let (refused, _, _) = send(fixture.app(), "PUT", &path, "image/png", b"GIF89a".to_vec()).await;

    assert_eq!(replaced, StatusCode::NO_CONTENT);
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "image/png");
    let shown = image::load_from_memory(&png).expect("a picture");
    assert_eq!((shown.width(), shown.height()), (300, 200));
    assert_eq!(card::read(&png).expect("the card").name, CARD);
    assert_eq!(refused, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn serves_a_thumbnail_and_makes_it_again_when_the_picture_changes() {
    let fixture = Fixture::new("characters-thumbnail");
    let path = format!("/api/characters/{CARD}/thumbnail");
    let replace = format!("/api/characters/{CARD}/picture");
    let kept = named(
        &fixture.data(),
        Kind::ThumbnailsAvatar,
        &format!("{CARD}.png"),
    );
    send(
        fixture.app(),
        "PUT",
        &replace,
        "image/png",
        picture(400, 400, [0, 0, 255]),
    )
    .await;

    let (status, headers, first) = fetch(fixture.app(), &path).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "image/jpeg");
    let small = image::load_from_memory(&first).expect("a thumbnail");
    assert_eq!((small.width(), small.height()), (96, 144));
    assert_eq!(
        fs::read(&kept).expect("the thumbnail is kept"),
        first.to_vec()
    );

    send(
        fixture.app(),
        "PUT",
        &replace,
        "image/png",
        picture(400, 400, [255, 255, 0]),
    )
    .await;
    let (_, _, second) = fetch(fixture.app(), &path).await;

    assert_ne!(second, first, "the old thumbnail outlived the picture");
    let (missing, _, _) = fetch(fixture.app(), "/api/characters/Nobody/thumbnail").await;
    assert_eq!(missing, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_cropped_picture_keeps_the_card_and_takes_the_cropped_size() {
    let fixture = Fixture::new("characters-crop");
    let path = format!("/api/characters/{CARD}/picture");
    ask(
        fixture.app(),
        "PATCH",
        &format!("/api/characters/{CARD}"),
        Some(json!({"description": "Counts in base two."})),
    )
    .await;
    let source = picture(400, 300, [0, 120, 0]);

    let (cropped, _, _) = send(
        fixture.app(),
        "PUT",
        &format!("{path}?x=10&y=20&width=100&height=150"),
        "image/png",
        source.clone(),
    )
    .await;
    let (_, _, small) = fetch(fixture.app(), &path).await;
    let (resized, _, _) = send(
        fixture.app(),
        "PUT",
        &format!("{path}?x=0&y=0&width=200&height=300&resize=true"),
        "image/png",
        source.clone(),
    )
    .await;
    let (_, _, large) = fetch(fixture.app(), &path).await;
    let (half, _, _) = send(
        fixture.app(),
        "PUT",
        &format!("{path}?x=0&y=0"),
        "image/png",
        source,
    )
    .await;

    assert_eq!(cropped, StatusCode::NO_CONTENT);
    assert_eq!(resized, StatusCode::NO_CONTENT);
    assert_eq!(size(&small), (100, 150));
    assert_eq!(size(&large), (512, 768));
    let kept = card::read(&large).expect("the card");
    assert_eq!(kept.name, CARD);
    assert_eq!(kept.description, "Counts in base two.");
    assert!(kept.unknown.contains_key("create_date"));
    assert_eq!(half, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_jpeg_picture_goes_into_the_card_as_a_png() {
    let fixture = Fixture::new("characters-jpeg");
    let path = format!("/api/characters/{CARD}/picture");
    let mut jpeg = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(64, 32, image::Rgb([9, 9, 9]))
        .write_to(&mut jpeg, image::ImageFormat::Jpeg)
        .expect("a JPEG");

    let (status, _, _) = send(fixture.app(), "PUT", &path, "image/jpeg", jpeg.into_inner()).await;
    let (_, _, png) = fetch(fixture.app(), &path).await;

    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(size(&png), (64, 32));
    assert_eq!(card::read(&png).expect("the card").name, CARD);
}

#[tokio::test]
async fn a_second_thumbnail_request_is_served_from_the_kept_one() {
    let fixture = Fixture::new("characters-thumbnail-cache");
    let path = format!("/api/characters/{CARD}/thumbnail");
    let kept = named(
        &fixture.data(),
        Kind::ThumbnailsAvatar,
        &format!("{CARD}.png"),
    );
    fetch(fixture.app(), &path).await;
    fs::write(&kept, b"kept bytes").expect("the kept thumbnail is replaced");

    let (_, _, second) = fetch(fixture.app(), &path).await;

    assert_eq!(&second[..], b"kept bytes");
}

#[tokio::test]
async fn exports_the_card_without_the_users_own_fields() {
    let fixture = Fixture::new("characters-export");
    ask(
        fixture.app(),
        "PATCH",
        &format!("/api/characters/{CARD}"),
        Some(json!({"extensions": {"fav": true}})),
    )
    .await;

    let (status, headers, png) =
        fetch(fixture.app(), &format!("/api/characters/{CARD}/export")).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "image/png");
    assert_eq!(
        headers[header::CONTENT_DISPOSITION],
        format!("attachment; filename=\"{CARD}.png\"")
    );
    let shared = card::read(&png).expect("the card");
    assert!(!shared.extensions.fav);
    assert!(!shared.unknown.contains_key("chat"));
    assert!(shared.unknown.contains_key("create_date"));
}

#[test]
fn the_document_describes_every_character_route() {
    let api: Value = serde_json::from_str(document()).expect("JSON");
    let paths = &api["paths"];

    for (path, method) in [
        ("/api/characters", "get"),
        ("/api/characters", "post"),
        ("/api/characters/{card}", "get"),
        ("/api/characters/{card}", "patch"),
        ("/api/characters/{card}", "delete"),
        ("/api/characters/{card}/rename", "post"),
        ("/api/characters/{card}/picture", "get"),
        ("/api/characters/{card}/picture", "put"),
        ("/api/characters/{card}/thumbnail", "get"),
        ("/api/characters/{card}/export", "get"),
        ("/api/characters/import", "post"),
        ("/api/characters/import-url", "post"),
        ("/api/characters/{card}/duplicate", "post"),
        ("/api/characters/{card}/world", "post"),
    ] {
        assert!(
            paths[path][method].is_object(),
            "{method} {path} is undocumented"
        );
    }
}

mod organise;
