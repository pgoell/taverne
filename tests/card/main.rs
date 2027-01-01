use serde_json::{Value, json};
use taverne::format::card::{self, Card, CardError, DepthPrompt};

const PIXEL: &[u8] = include_bytes!("pixel.png");

#[test]
fn a_png_without_a_card_says_so() {
    assert!(matches!(card::read(PIXEL), Err(CardError::NoCard)));
}

#[test]
fn a_v1_card_reads_with_the_defaults_for_what_it_lacks() {
    let v1 = card::read(&png_with("chara", &v1_card())).unwrap();

    assert_shared_fields(&v1);
    assert_eq!(v1.creator_notes, "");
    assert_eq!(v1.alternate_greetings, [] as [String; 0]);
    assert_eq!(v1.character_book, None);
    assert_eq!(v1.extensions.depth_prompt, DepthPrompt::default());
    assert_eq!(v1.unknown["avatar"], "ada.png");
}

#[test]
fn a_v2_card_reads_every_field_it_holds() {
    let v2 = card::read(&png_with("chara", &v2_card())).unwrap();

    assert_shared_fields(&v2);
    assert_eq!(v2.creator_notes, "mine");
    assert_eq!(v2.system_prompt, "be brief");
    assert_eq!(v2.post_history_instructions, "stay in character");
    assert_eq!(v2.alternate_greetings, ["Hi"]);
    assert_eq!(v2.creator, "pgoell");
    assert_eq!(v2.character_version, "1.2");
    assert_eq!(v2.character_book, Some(json!({"entries": []})));
    assert_eq!(v2.extensions.world, "Difference Engine");
    assert_eq!(
        v2.extensions.depth_prompt,
        DepthPrompt {
            prompt: "she hums".to_owned(),
            depth: 2,
            role: "user".to_owned(),
            ..DepthPrompt::default()
        }
    );
}

#[test]
fn a_v3_card_reads_as_the_same_card_with_its_own_keys_kept() {
    let v2 = card::read(&png_with("chara", &v2_card())).unwrap();
    let v3 = card::read(&png_with("ccv3", &v3_card())).unwrap();

    assert_shared_fields(&v3);
    assert_eq!(
        v3.unknown_data["group_only_greetings"],
        json!(["Hello all"])
    );
    assert_eq!(
        Card {
            nickname: None,
            unknown_data: v2.unknown_data.clone(),
            ..v3
        },
        v2
    );
}

#[test]
fn a_nickname_is_written_as_it_was_read_and_only_where_there_was_one() {
    for (held, chat_name) in [
        (None, "Ada"),
        (Some(""), "Ada"),
        (Some("  "), "Ada"),
        (Some(" Addie "), "Addie"),
    ] {
        let mut raw = v2_card();
        if let Some(nickname) = held {
            raw["data"]["nickname"] = nickname.into();
        }

        let read = card::read(&png_with("chara", &raw)).unwrap();
        let written = card::write(PIXEL, &read).unwrap();

        assert_eq!(read.name, "Ada");
        assert_eq!(read.chat_name(), chat_name, "{held:?}");
        for chunk in ["chara", "ccv3"] {
            let data = &chunk_card(&written, chunk)["data"];
            assert_eq!(
                data.get("nickname").and_then(Value::as_str),
                held,
                "{chunk}"
            );
        }
    }
}

fn assert_shared_fields(card: &Card) {
    assert_eq!(card.name, "Ada");
    assert_eq!(card.description, "a tinkerer");
    assert_eq!(card.personality, "curious");
    assert_eq!(card.scenario, "a workshop");
    assert_eq!(card.first_mes, "Hello");
    assert_eq!(card.mes_example, "<START>");
    assert_eq!(card.tags, ["engine"]);
    assert_eq!(card.extensions.talkativeness, 0.7);
    assert!(card.extensions.fav);
}

#[test]
fn the_data_fields_win_over_the_v1_copies() {
    let mut raw = v2_card();
    raw["name"] = "stale".into();
    raw["first_mes"] = "stale".into();
    raw["talkativeness"] = 0.1.into();

    let card = card::read(&png_with("chara", &raw)).unwrap();
    assert_eq!(card.name, "Ada");
    assert_eq!(card.first_mes, "Hello");
    assert_eq!(card.extensions.talkativeness, 0.7);
}

#[test]
fn a_change_keeps_every_unknown_key_at_every_level() {
    let stored = png_with("ccv3", &v3_card());
    let mut card = card::read(&stored).unwrap();
    card.description = "a tinkerer and a wit".to_owned();

    let written = card::write(&stored, &card).unwrap();
    let back = card::read(&written).unwrap();

    assert_eq!(back.description, "a tinkerer and a wit");
    assert_eq!(back.unknown["avatar"], "ada.png");
    assert_eq!(back.unknown["create_date"], "2024-1-1@0h0m0s");
    assert_eq!(
        back.unknown_data["group_only_greetings"],
        json!(["Hello all"])
    );
    assert_eq!(back.nickname.as_deref(), Some("Addie"));
    assert_eq!(back.extensions.unknown["x-own"], json!({"depth": [1]}));
    assert_eq!(back, card);
}

#[test]
fn a_written_png_holds_a_v2_chara_chunk_and_a_v3_ccv3_chunk() {
    let card = card::read(&png_with("chara", &v1_card())).unwrap();
    let written = card::write(PIXEL, &card).unwrap();
    let chara = chunk_card(&written, "chara");
    let ccv3 = chunk_card(&written, "ccv3");

    assert_eq!(chara["spec"], "chara_card_v2");
    assert_eq!(chara["spec_version"], "2.0");
    assert_eq!(ccv3["spec"], "chara_card_v3");
    assert_eq!(ccv3["spec_version"], "3.0");

    for (key, value) in [
        ("name", json!("Ada")),
        ("description", json!("a tinkerer")),
        ("personality", json!("curious")),
        ("first_mes", json!("Hello")),
        ("mes_example", json!("<START>")),
        ("scenario", json!("a workshop")),
        ("talkativeness", json!(0.7)),
        ("fav", json!(true)),
        ("tags", json!(["engine"])),
        ("avatar", json!("ada.png")),
    ] {
        assert_eq!(chara[key], value, "top-level {key}");
        assert_eq!(ccv3[key], value, "top-level {key}");
    }

    assert_eq!(chara["data"]["name"], "Ada");
    assert_eq!(chara["data"]["alternate_greetings"], json!([]));
    assert_eq!(chara["data"]["extensions"]["world"], "");
    assert_eq!(
        chara["data"]["extensions"]["depth_prompt"],
        json!({"prompt": "", "depth": 4, "role": "system"})
    );
    assert_eq!(chara["data"].get("character_book"), None);
}

#[test]
fn the_ccv3_chunk_wins_over_chara() {
    let one = png_with("chara", &json!({"name": "Old"}));
    let both = with_text_chunk(&one, "ccv3", &json!({"name": "New"}));
    assert_eq!(card::read(&both).unwrap().name, "New");
}

#[test]
fn a_card_that_is_not_a_v2_shape_reads_as_defaults() {
    let bare = card::read(&png_with("chara", &json!([1, 2]))).unwrap();
    assert_eq!(bare, Card::default());

    let messy = card::read(&png_with(
        "chara",
        &json!({"name": 5, "tags": "engine", "data": {"extensions": 3, "alternate_greetings": ["Hi", 4]}}),
    ))
    .unwrap();
    assert_eq!(messy.name, "");
    assert_eq!(messy.tags, [] as [String; 0]);
    assert_eq!(messy.alternate_greetings, ["Hi"]);
    assert_eq!(messy.extensions.talkativeness, 0.5);
}

#[test]
fn writing_again_replaces_the_card_and_keeps_the_image() {
    let first = card::write(
        PIXEL,
        &Card {
            name: "Ada".to_owned(),
            ..Card::default()
        },
    )
    .unwrap();
    let second = card::write(
        &first,
        &Card {
            name: "Bob".to_owned(),
            ..Card::default()
        },
    )
    .unwrap();
    assert_eq!(card::read(&second).unwrap().name, "Bob");
    assert_eq!(second.len(), first.len());
    assert_eq!(second[..PIXEL.len() - 12], PIXEL[..PIXEL.len() - 12]);
}

#[test]
fn a_damaged_file_is_refused() {
    let mut damaged = PIXEL.to_vec();
    damaged[20] ^= 1;
    assert!(matches!(card::read(&damaged), Err(CardError::Checksum)));
    assert!(matches!(
        card::read(&PIXEL[..40]),
        Err(CardError::Truncated)
    ));
    assert!(matches!(card::read(b"GIF89a"), Err(CardError::NotPng)));
}

fn v1_card() -> Value {
    json!({
        "name": "Ada",
        "description": "a tinkerer",
        "personality": "curious",
        "scenario": "a workshop",
        "first_mes": "Hello",
        "mes_example": "<START>",
        "talkativeness": "0.7",
        "fav": "true",
        "tags": ["engine"],
        "avatar": "ada.png",
        "chat": "Ada - 2024-1-1",
        "create_date": "2024-1-1@0h0m0s",
    })
}

fn v2_card() -> Value {
    json!({
        "spec": "chara_card_v2",
        "spec_version": "2.0",
        "avatar": "ada.png",
        "chat": "Ada - 2024-1-1",
        "create_date": "2024-1-1@0h0m0s",
        "data": {
            "name": "Ada",
            "description": "a tinkerer",
            "personality": "curious",
            "scenario": "a workshop",
            "first_mes": "Hello",
            "mes_example": "<START>",
            "creator_notes": "mine",
            "system_prompt": "be brief",
            "post_history_instructions": "stay in character",
            "alternate_greetings": ["Hi"],
            "tags": ["engine"],
            "creator": "pgoell",
            "character_version": "1.2",
            "character_book": {"entries": []},
            "extensions": {
                "talkativeness": 0.7,
                "fav": true,
                "world": "Difference Engine",
                "depth_prompt": {"prompt": "she hums", "depth": 2, "role": "user"},
                "x-own": {"depth": [1]},
            },
        },
    })
}

fn v3_card() -> Value {
    let mut card = v2_card();
    card["spec"] = "chara_card_v3".into();
    card["spec_version"] = "3.0".into();
    card["data"]["nickname"] = "Addie".into();
    card["data"]["group_only_greetings"] = json!(["Hello all"]);
    card["data"]["creation_date"] = 1_700_000_000.into();
    card
}

fn png_with(keyword: &str, card: &Value) -> Vec<u8> {
    with_text_chunk(PIXEL, keyword, card)
}

fn with_text_chunk(png: &[u8], keyword: &str, card: &Value) -> Vec<u8> {
    let mut data = keyword.as_bytes().to_vec();
    data.push(0);
    data.extend_from_slice(base64_of(&card.to_string()).as_bytes());

    let end = png.len() - 12;
    let mut checksum = crc32fast::Hasher::new();
    checksum.update(b"tEXt");
    checksum.update(&data);
    let mut out = png[..end].to_vec();
    out.extend_from_slice(&u32::try_from(data.len()).unwrap().to_be_bytes());
    out.extend_from_slice(b"tEXt");
    out.extend_from_slice(&data);
    out.extend_from_slice(&checksum.finalize().to_be_bytes());
    out.extend_from_slice(&png[end..]);
    out
}

fn chunk_card(png: &[u8], keyword: &str) -> Value {
    let mut rest = &png[8..];
    while rest.len() >= 12 {
        let length = u32::from_be_bytes(rest[..4].try_into().unwrap()) as usize;
        let data = &rest[8..8 + length];
        let tagged = data.starts_with(keyword.as_bytes()) && data.get(keyword.len()) == Some(&0);
        if &rest[4..8] == b"tEXt" && tagged {
            let text = &data[keyword.len() + 1..];
            let json =
                base64::Engine::decode(&base64::engine::general_purpose::STANDARD, text).unwrap();
            return serde_json::from_slice(&json).unwrap();
        }
        rest = &rest[12 + length..];
    }
    panic!("the PNG holds no {keyword} chunk");
}

fn base64_of(text: &str) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(text)
}
