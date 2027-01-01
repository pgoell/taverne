use std::fs;
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::Duration;

use axum::http::StatusCode;
use serde_json::json;
use taverne::format::card::{self, Card};
use taverne::format::picture;
use taverne::store::characters::Characters;
use taverne::store::chats::{ChatError, Chats, Overwrite};
use taverne::store::data_dir::Kind;
use taverne::store::worlds::Worlds;

use crate::{NOW, Scratch, chunk, png_solid, send_bytes, send_json, signature_and_iend, zip_of};

#[test]
fn chat_mutations_refuse_corrupt_lines_invalid_utf8_and_malformed_headers() {
    let scratch = Scratch::new("chat-corrupt");
    let chats = Chats::new(scratch.data.clone());
    let cases: [(&str, &[u8]); 5] = [
        (
            "corrupt_line",
            b"{\"chat_metadata\":{}}\n{\"name\":\"Ada\",\"mes\":\"hi\"}\nnot json\n{\"name\":\"Ada\",\"mes\":\"bye\"}",
        ),
        (
            "falsy_line",
            b"{\"chat_metadata\":{}}\nnull\n{\"name\":\"Ada\",\"mes\":\"hi\"}",
        ),
        (
            "malformed_header",
            b"not json\n{\"name\":\"Ada\",\"mes\":\"hi\"}",
        ),
        ("blank_first_line", b"\n{\"name\":\"Ada\",\"mes\":\"hi\"}"),
        (
            "invalid_utf8",
            b"{\"chat_metadata\":{}}\n{\"name\":\"Ada\",\"mes\":\"\xff\xfe\"}",
        ),
    ];

    for (name, bytes) in cases {
        let path = scratch
            .data
            .file(Kind::Chats, &["Ada", &format!("{name}.jsonl")])
            .unwrap();
        scratch.data.write(&path, &mut &bytes[..]).unwrap();

        let opened = chats.open("Ada", name).expect("read-only open works");
        assert!(
            chats
                .set_metadata("Ada", name, "k", Some(json!(1)))
                .is_err(),
            "{name}"
        );
        assert!(
            chats
                .update_metadata("Ada", name, "k", |_| Some(json!(1)))
                .is_err(),
            "{name}"
        );
        assert!(
            chats
                .change("Ada", name, &opened.revision, NOW, |held| {
                    let _ = held.edit(0, "changed");
                    Ok(())
                })
                .is_err(),
            "{name}"
        );
        assert!(
            chats
                .save("Ada", name, &opened.chat, Overwrite::Checked, NOW)
                .is_err(),
            "{name}"
        );
        assert_eq!(fs::read(&path).unwrap(), bytes, "{name} bytes changed");

        let renamed = chats
            .rename_seen("Ada", name, &format!("{name}_moved"), &opened.revision)
            .expect("rename_seen still works");
        chats
            .delete_seen("Ada", &renamed, &opened.revision)
            .expect("delete_seen still works");
    }
}

#[test]
fn an_empty_chat_skips_an_unchanged_update_but_refuses_a_set() {
    let scratch = Scratch::new("chat-empty");
    let chats = Chats::new(scratch.data.clone());
    let path = scratch
        .data
        .file(Kind::Chats, &["Ada", "empty.jsonl"])
        .unwrap();
    scratch.data.write(&path, &mut &b""[..]).unwrap();

    assert!(
        !chats
            .update_metadata("Ada", "empty", "k", |_| None)
            .unwrap()
    );
    assert!(matches!(
        chats.set_metadata("Ada", "empty", "k", None),
        Err(ChatError::NoHeader(_))
    ));
}

#[tokio::test]
async fn malformed_card_patch_returns_400_and_keeps_extensions_and_depth_prompt() {
    let scratch = Scratch::new("card-patch");
    let cards = Characters::new(scratch.data.clone());
    let mut initial = Card {
        name: "Ada".to_owned(),
        description: "Original".to_owned(),
        ..Card::default()
    };
    initial.extensions.world = "Atlas".to_owned();
    initial.extensions.fav = true;
    initial
        .extensions
        .unknown
        .insert("x_keep".to_owned(), json!({"a": 1}));
    initial.extensions.depth_prompt.prompt = "stay sharp".to_owned();
    initial
        .extensions
        .depth_prompt
        .unknown
        .insert("scan".to_owned(), json!(true));
    cards.create(&initial, None).unwrap();

    for bad in [
        json!({"extensions": false}),
        json!({"extensions": 123}),
        json!({"description": 42}),
        json!({"tags": "nope"}),
        json!({"extensions": {"depth_prompt": "bad"}}),
        json!({"extensions": {"fav": "yes"}}),
    ] {
        let (status, _) = send_json(scratch.app(), "PATCH", "/api/characters/Ada", Some(bad)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    let (status, _) = send_json(
        scratch.app(),
        "PATCH",
        "/api/characters/Ada",
        Some(json!({"extensions": {"depth_prompt": {"prompt": "updated"}}})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let stored = cards.read("Ada").unwrap().card;
    assert_eq!(stored.description, "Original");
    assert_eq!(stored.extensions.world, "Atlas");
    assert!(stored.extensions.fav);
    assert_eq!(stored.extensions.unknown["x_keep"], json!({"a": 1}));
    assert_eq!(stored.extensions.depth_prompt.prompt, "updated");
    assert_eq!(stored.extensions.depth_prompt.unknown["scan"], json!(true));
}

#[tokio::test]
async fn invalid_png_replacement_leaves_working_character_picture_intact() {
    let scratch = Scratch::new("bad-png");
    let cards = Characters::new(scratch.data.clone());
    let valid_pic = png_solid(20, 20, [10, 20, 30]);
    cards
        .create(
            &Card {
                name: "Ada".to_owned(),
                ..Card::default()
            },
            Some(&valid_pic),
        )
        .unwrap();
    let before = cards.png("Ada").unwrap();

    let status = send_bytes(
        scratch.app(),
        "PUT",
        "/api/characters/Ada/picture",
        "image/png",
        signature_and_iend(),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(cards.png("Ada").unwrap(), before);
}

#[test]
fn a_card_in_a_picture_past_the_decode_limits_is_still_edited_renamed_and_exported() {
    for (width, height) in [(picture::MAX_IMAGE_DIMENSION + 1, 1_u32), (8193, 8193)] {
        let scratch = Scratch::new("oversized-card");
        let cards = Characters::new(scratch.data.clone());
        let mut header = [width.to_be_bytes(), height.to_be_bytes()].concat();
        header.extend([8, 2, 0, 0, 0]);
        let end = signature_and_iend();
        let pixels = [
            &end[..8],
            &chunk(*b"IHDR", &header),
            &chunk(*b"IDAT", b"pixels"),
        ]
        .concat();
        let png = card::write(&[&pixels, &end[8..]].concat(), &Card::default()).unwrap();
        let path = scratch.data.file(Kind::Characters, &["Big.png"]).unwrap();
        scratch.data.write(&path, &mut &png[..]).unwrap();

        cards
            .change("Big", |card| "Edited.".clone_into(&mut card.description))
            .unwrap();
        let stem = cards.rename("Big", "Vast").unwrap().stem;

        assert_eq!(cards.read(&stem).unwrap().card.description, "Edited.");
        assert!(cards.export(&stem).unwrap().starts_with(&pixels));
        assert!(cards.set_picture(&stem, &png).is_err());
        assert!(picture::as_png(&png, None).is_err());
        assert!(picture::thumbnail(&png, picture::Shape::Card).is_err());
    }
}

#[test]
fn byaf_duplicate_and_untitled_scenarios_allocate_unique_chats() {
    let scratch = Scratch::new("byaf-scenarios");
    let cards = Characters::new(scratch.data.clone());
    let manifest = json!({
        "schemaVersion": 1,
        "characters": ["characters/c1/character.json"],
        "scenarios": [
            "scenarios/s1.json",
            "scenarios/s2.json",
            "scenarios/s3.json",
            "scenarios/s4.json",
            "scenarios/s5.json",
            "scenarios/s6.json",
        ],
    });
    let character = json!({"name": "Mira", "persona": "Guard."});
    let archive = zip_of(&[
        ("manifest.json", manifest.to_string().as_bytes()),
        (
            "characters/c1/character.json",
            character.to_string().as_bytes(),
        ),
        (
            "scenarios/s1.json",
            json!({"title": "Gate", "firstMessages": [{"text": "first"}]})
                .to_string()
                .as_bytes(),
        ),
        (
            "scenarios/s2.json",
            json!({"title": "Gate", "firstMessages": [{"text": "second"}]})
                .to_string()
                .as_bytes(),
        ),
        (
            "scenarios/s3.json",
            json!({"firstMessages": [{"text": "third"}]})
                .to_string()
                .as_bytes(),
        ),
        (
            "scenarios/s4.json",
            json!({"title": "", "firstMessages": [{"text": "fourth"}]})
                .to_string()
                .as_bytes(),
        ),
        (
            "scenarios/s5.json",
            json!({"title": "Gate?", "firstMessages": [{"text": "fifth"}]})
                .to_string()
                .as_bytes(),
        ),
        (
            "scenarios/s6.json",
            json!({"title": "Gate!", "firstMessages": [{"text": "sixth"}]})
                .to_string()
                .as_bytes(),
        ),
    ]);

    let made = cards.import_file(&archive, "User").unwrap();
    let chats = scratch.data.chats(&made.stem).unwrap();
    assert_eq!(chats.len(), 6);
    let linked = made.card.unknown["chat"].as_str().unwrap();
    let linked_path = scratch
        .data
        .file(Kind::Chats, &[&made.stem, &format!("{linked}.jsonl")])
        .unwrap();
    assert!(fs::read_to_string(linked_path).unwrap().contains("first"));
}

#[test]
fn charx_and_byaf_colliding_imports_use_new_stem_and_keep_unrelated_files() {
    let scratch = Scratch::new("charx-stem");
    let cards = Characters::new(scratch.data.clone());
    let icon = png_solid(8, 8, [10, 20, 30]);
    let make_charx = |ext: &str, sprite_bytes: &[u8]| {
        let card = json!({
            "spec": "chara_card_v3",
            "spec_version": "3.0",
            "data": {
                "name": "Iris",
                "assets": [
                    {"type": "icon", "uri": "embeded://icon.png", "name": "main", "ext": "png"},
                    {"type": "emotion", "uri": format!("embeded://joy.{ext}"), "name": "joy", "ext": ext},
                ]
            }
        });
        zip_of(&[
            ("card.json", card.to_string().as_bytes()),
            ("icon.png", &icon),
            (&format!("joy.{ext}"), sprite_bytes),
        ])
    };

    let first = cards
        .import_file(&make_charx("png", b"first-joy"), "User")
        .unwrap();
    assert_eq!(first.stem, "Iris");
    let note_path = scratch
        .data
        .file(Kind::Characters, &["Iris", "joy.txt"])
        .unwrap();
    scratch
        .data
        .write(&note_path, &mut &b"keep me"[..])
        .unwrap();

    let second = cards
        .import_file(&make_charx("webp", b"second-joy"), "User")
        .unwrap();
    assert_eq!(second.stem, "Iris1");

    let first_sprite = scratch
        .data
        .file(Kind::Characters, &["Iris", "joy.png"])
        .unwrap();
    let second_sprite = scratch
        .data
        .file(Kind::Characters, &["Iris1", "joy.webp"])
        .unwrap();
    assert_eq!(fs::read(first_sprite).unwrap(), b"first-joy");
    assert_eq!(fs::read(second_sprite).unwrap(), b"second-joy");
    assert_eq!(fs::read(&note_path).unwrap(), b"keep me");

    let replace_card = json!({
        "spec": "chara_card_v3",
        "spec_version": "3.0",
        "data": {
            "name": "Zoe",
            "assets": [
                {"type": "emotion", "uri": "embeded://joy.png", "name": "joy", "ext": "png"},
                {"type": "emotion", "uri": "embeded://joy.webp", "name": "joy", "ext": "webp"},
            ]
        }
    });
    let zoe_note = scratch
        .data
        .file(Kind::Characters, &["Zoe", "joy.txt"])
        .unwrap();
    scratch
        .data
        .write(&zoe_note, &mut &b"keep zoe"[..])
        .unwrap();
    let zoe_zip = zip_of(&[
        ("card.json", replace_card.to_string().as_bytes()),
        ("joy.png", b"old-png"),
        ("joy.webp", b"new-webp"),
    ]);
    let zoe = cards.import_file(&zoe_zip, "User").unwrap();
    assert_eq!(zoe.stem, "Zoe");
    assert!(
        !scratch
            .data
            .file(Kind::Characters, &["Zoe", "joy.png"])
            .unwrap()
            .exists()
    );
    assert_eq!(
        fs::read(
            scratch
                .data
                .file(Kind::Characters, &["Zoe", "joy.webp"])
                .unwrap()
        )
        .unwrap(),
        b"new-webp"
    );
    assert_eq!(fs::read(&zoe_note).unwrap(), b"keep zoe");

    let byaf_archive = |alt_bytes: &[u8]| {
        let manifest = json!({"schemaVersion": 1, "characters": ["c.json"]});
        let character = json!({
            "name": "Mira",
            "images": [
                {"path": "main.png", "label": "main"},
                {"path": "alt.png", "label": "smile"},
            ]
        });
        zip_of(&[
            ("manifest.json", manifest.to_string().as_bytes()),
            ("c.json", character.to_string().as_bytes()),
            ("main.png", &icon),
            ("alt.png", alt_bytes),
        ])
    };
    let m1 = cards.import_file(&byaf_archive(b"m1"), "User").unwrap();
    let m2 = cards.import_file(&byaf_archive(b"m2"), "User").unwrap();
    assert_eq!((m1.stem.as_str(), m2.stem.as_str()), ("Mira", "Mira1"));
    assert_eq!(
        fs::read(
            scratch
                .data
                .file(Kind::Characters, &["Mira", "smile (1).png"])
                .unwrap()
        )
        .unwrap(),
        b"m1"
    );
    assert_eq!(
        fs::read(
            scratch
                .data
                .file(Kind::Characters, &["Mira1", "smile (1).png"])
                .unwrap()
        )
        .unwrap(),
        b"m2"
    );
}

#[tokio::test]
async fn malformed_lorebook_fails_and_colliding_lorebook_does_not_overwrite() {
    let scratch = Scratch::new("world-collision");
    let cards = Characters::new(scratch.data.clone());
    let worlds = Worlds::new(&scratch.data);
    worlds
        .save(
            "Atlas",
            &json!({"entries": {"0": {"content": "User book"}}}),
        )
        .unwrap();

    let mut bad_card = Card {
        name: "Bad".to_owned(),
        ..Card::default()
    };
    bad_card.character_book = Some(json!({"name": "Atlas", "entries": false}));
    cards.create(&bad_card, None).unwrap();

    let (status, _) = send_json(scratch.app(), "POST", "/api/characters/Bad/world", None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        worlds.stored("Atlas").unwrap()["entries"]["0"]["content"],
        "User book"
    );

    let mut good_card = Card {
        name: "Good".to_owned(),
        ..Card::default()
    };
    good_card.character_book = Some(json!({
        "name": "Atlas",
        "entries": [{"keys": ["tea"], "content": "Card book", "enabled": true}]
    }));
    cards.create(&good_card, None).unwrap();

    let (status, shown) =
        send_json(scratch.app(), "POST", "/api/characters/Good/world", None).await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    assert_eq!(shown["card"]["data"]["extensions"]["world"], "Atlas (1)");
    assert_eq!(
        worlds.stored("Atlas").unwrap()["entries"]["0"]["content"],
        "User book"
    );
    assert_eq!(
        worlds.stored("Atlas (1)").unwrap()["entries"]["0"]["content"],
        "Card book"
    );
}

#[tokio::test]
async fn parallel_character_creates_and_patches_preserve_all_writes() {
    let scratch = Scratch::new("parallel-chars");
    let data = scratch.data.clone();
    let handles: Vec<_> = (0..12)
        .map(|_| {
            let data = data.clone();
            thread::spawn(move || {
                Characters::new(data)
                    .create(
                        &Card {
                            name: "Ada".to_owned(),
                            ..Card::default()
                        },
                        None,
                    )
                    .unwrap()
                    .stem
            })
        })
        .collect();
    let mut stems: Vec<String> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    stems.sort();
    stems.dedup();
    assert_eq!(stems.len(), 12);

    let app = scratch.app();
    let cards = Characters::new(data);
    let writer = cards.clone();
    let editing = Arc::new(Barrier::new(2));
    let held = Arc::clone(&editing);
    let change = thread::spawn(move || {
        writer
            .change("Ada", |card| {
                held.wait();
                held.wait();
                card.description = "Updated".to_owned();
            })
            .unwrap();
    });

    editing.wait();
    let patch = send_json(
        app,
        "PATCH",
        "/api/characters/Ada",
        Some(json!({"extensions": {"x_concurrent": 42}})),
    );
    tokio::pin!(patch);
    let waiting = tokio::time::timeout(Duration::from_millis(100), &mut patch)
        .await
        .is_err();
    editing.wait();
    change.join().unwrap();
    assert!(waiting, "PATCH completed while the writer held the lock");
    let (status, shown) = patch.await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    let card = cards.read("Ada").unwrap().card;
    assert_eq!(card.description, "Updated");
    assert_eq!(card.extensions.unknown["x_concurrent"], json!(42));
}

#[tokio::test]
async fn linking_a_world_preserves_a_concurrent_card_change() {
    let scratch = Scratch::new("link-change");
    let cards = Characters::new(scratch.data.clone());
    cards
        .create(
            &Card {
                name: "Ada".to_owned(),
                ..Card::default()
            },
            None,
        )
        .unwrap();
    let app = scratch.app();
    let editing = Arc::new(Barrier::new(2));
    let ready = Arc::clone(&editing);
    let writer = cards.clone();
    let change = thread::spawn(move || {
        writer
            .change("Ada", |card| {
                card.description = "Updated".to_owned();
                ready.wait();
            })
            .unwrap();
    });

    editing.wait();
    let (status, _) = send_json(
        app,
        "PUT",
        "/api/characters/Ada/world",
        Some(json!({"name":"Atlas"})),
    )
    .await;
    change.join().unwrap();
    assert_eq!(status, StatusCode::NO_CONTENT);
    let card = cards.read("Ada").unwrap().card;
    assert_eq!(card.description, "Updated");
    assert_eq!(card.extensions.world, "Atlas");
}
