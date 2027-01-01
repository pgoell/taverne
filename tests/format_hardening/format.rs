use serde_json::{Map, Value, json};
use taverne::format::card::{self, Card, CardError, charx};
use taverne::format::chat::Chat;
use taverne::format::import::{ImportError, Names, Source, convert};
use taverne::format::lorebook::{self, LorebookError};
use taverne::format::picture::{self, Crop, PictureError};
use taverne::format::quick_reply::Set;

use crate::{NOW, PIXEL, chunk, png_solid, signature_and_iend, zip_of};

#[test]
fn card_preserves_unknown_depth_prompt_keys_top_level_extensions_and_fallbacks() {
    let raw = json!({
        "spec": "chara_card_v2",
        "spec_version": "2.0",
        "description": "top description",
        "tags": ["top-tag"],
        "nickname": "TopNick",
        "extensions": {
            "x_top_only": {"nested": [1, 2]},
            "x_shared": "from-top",
            "world": "TopWorld",
            "depth_prompt": {
                "prompt": "top prompt",
                "depth": 3,
                "role": "assistant",
                "x_dp_top": true
            }
        },
        "data": {
            "name": "Ada",
            "description": 12345,
            "tags": "not-an-array",
            "nickname": false,
            "extensions": {
                "x_shared": "from-data",
                "x_data_only": 9,
                "depth_prompt": {
                    "prompt": "data prompt",
                    "x_dp_data": "kept"
                }
            }
        }
    });

    let card = Card::from_value(&raw);
    assert_eq!(card.description, "top description");
    assert_eq!(card.tags, ["top-tag"]);
    assert_eq!(card.nickname.as_deref(), Some("TopNick"));
    assert_eq!(card.extensions.world, "TopWorld");
    assert_eq!(
        card.extensions.unknown["x_top_only"],
        json!({"nested": [1, 2]})
    );
    assert_eq!(card.extensions.unknown["x_shared"], json!("from-data"));
    assert_eq!(card.extensions.unknown["x_data_only"], json!(9));
    assert_eq!(card.extensions.depth_prompt.prompt, "data prompt");
    assert_eq!(card.extensions.depth_prompt.depth, 3);
    assert_eq!(card.extensions.depth_prompt.role, "assistant");
    assert_eq!(
        card.extensions.depth_prompt.unknown["x_dp_top"],
        json!(true)
    );
    assert_eq!(
        card.extensions.depth_prompt.unknown["x_dp_data"],
        json!("kept")
    );

    let written = card::write(PIXEL, &card).unwrap();
    let back = card::read(&written).unwrap();
    assert_eq!(back, card);
}

#[test]
fn invalid_png_and_oversized_or_extreme_crops_are_handled_safely() {
    let fake_png = signature_and_iend();
    assert!(matches!(
        card::write(&fake_png, &Card::default()),
        Err(CardError::Truncated | CardError::Invalid(_))
    ));
    assert!(matches!(
        picture::as_png(&fake_png, None),
        Err(PictureError::Unreadable(_))
    ));

    let valid_pic = png_solid(20, 20, [10, 20, 30]);
    let out_of_bounds = picture::as_png(
        &valid_pic,
        Some(Crop {
            x: 0,
            y: 0,
            width: 100_000,
            height: 100_000,
            resize: false,
        }),
    );
    assert!(matches!(out_of_bounds, Err(PictureError::CropOutOfBounds)));

    for (w, h) in [(1, 2000), (2000, 1)] {
        let strip = png_solid(w, h, [100, 150, 200]);
        let resized = picture::as_png(
            &strip,
            Some(Crop {
                x: 0,
                y: 0,
                width: w,
                height: h,
                resize: true,
            }),
        )
        .expect("extreme aspect ratio crops before resize");
        let decoded = image::load_from_memory(&resized).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (512, 768));
    }
}

#[test]
fn invalid_swipe_id_keeps_edits_and_huge_send_date_does_not_amplify() {
    for bad_id in ["-1", "99", "1.5", "\"0\"", "18446744073709551615"] {
        let stored = format!(
            "{{\"chat_metadata\":{{\"tainted\":true}}}}\n{{\"name\":\"Ada\",\"is_user\":false,\"mes\":\"orig\",\"swipes\":[\"a\",\"b\"],\"swipe_id\":{bad_id}}}"
        );
        let mut chat = Chat::parse(&stored);
        let shown = chat.message(0).unwrap().shown_swipe().unwrap();
        assert!(chat.edit(0, "edited"), "{bad_id}");
        assert_eq!(
            chat.message(0).unwrap().swipe(shown),
            Some("edited"),
            "{bad_id}"
        );
        let other = 1 - shown;
        assert!(chat.pick_swipe(0, other), "{bad_id}");
        assert!(chat.pick_swipe(0, shown), "{bad_id}");
        assert_eq!(chat.message(0).unwrap().text(), "edited", "{bad_id}");
    }

    let huge_date = "x".repeat(200_000);
    let swipes: Vec<String> = (0..5_000).map(|i| format!("s{i}")).collect();
    let msg = json!({
        "name": "Ada",
        "is_user": false,
        "send_date": huge_date,
        "mes": "s0",
        "swipes": swipes,
        "swipe_id": 0,
    });
    let mut chat = Chat::parse(&format!("{{\"chat_metadata\":{{}}}}\n{msg}"));
    assert!(chat.edit(0, "updated"));
    let info = chat.lines()[0]["swipe_info"].as_array().unwrap();
    assert!(info.len() <= 4096);
    assert!(info[0].get("send_date").is_none());
    assert!(chat.render().len() < 2_000_000);
}

#[test]
fn kobold_bounds_quick_reply_float_version_lorebook_and_archive_limits() {
    assert_eq!(
        lorebook::from_character_book(&json!({"entries": false})),
        Err(LorebookError::InvalidEntries)
    );
    assert_eq!(
        lorebook::from_character_book(&json!([1, 2])),
        Err(LorebookError::NotObject)
    );

    let huge_name = "A".repeat(100_000);
    let actions = vec![json!(0); 1_000];
    let bomb = json!({
        "savedsettings": {"chatname": "User", "chatopponent": huge_name},
        "actions": actions,
    });
    let res = convert(
        &bomb.to_string(),
        Source::Json,
        Names {
            user: "Pat",
            character: "Ada",
        },
        NOW,
    );
    assert!(matches!(res, Err(ImportError::TooLarge)));

    let float_v2: Map<String, Value> = serde_json::from_str(
        r#"{"version":2.0,"name":"Float","custom":true,"qrList":[{"id":1,"label":"Go","message":"/echo hi"}]}"#,
    )
    .unwrap();
    let set = Set::from_fields(&float_v2);
    assert_eq!(set.replies.len(), 1);
    assert_eq!(set.replies[0].label, "Go");
    assert_eq!(set.to_fields()["custom"], json!(true));

    let no_version_v2: Map<String, Value> = serde_json::from_str(
        r#"{"name":"NoVer","custom":42,"qrList":[{"id":1,"label":"Keep","message":"/echo keep"}]}"#,
    )
    .unwrap();
    let set2 = Set::from_fields(&no_version_v2);
    assert_eq!(set2.replies.len(), 1);
    assert_eq!(set2.to_fields()["custom"], json!(42));

    let many_assets: Vec<Value> = (0..5000)
        .map(|i| json!({"type": "emotion", "uri": format!("embeded://a{i}.png"), "name": format!("a{i}"), "ext": "png"}))
        .collect();
    let oversized_card = json!({
        "spec": "chara_card_v3",
        "data": {"name": "Many", "assets": many_assets}
    });
    let oversized_zip = zip_of(&[("card.json", oversized_card.to_string().as_bytes())]);
    assert!(matches!(
        charx::read(&oversized_zip),
        Err(CardError::Invalid(_))
    ));
}

#[test]
fn a_card_write_wants_a_header_with_a_size_and_image_data() {
    let empty = signature_and_iend();
    let end = &empty[8..];
    let with = |header: &[u8], data: &[u8]| {
        let mut png = empty[..8].to_vec();
        png.extend(chunk(*b"IHDR", header));
        png.extend(chunk(*b"IDAT", data));
        png.extend_from_slice(end);
        card::write(&png, &Card::default())
    };
    let sized = |width: u32, height: u32| {
        let mut header = [width.to_be_bytes(), height.to_be_bytes()].concat();
        header.extend([8, 2, 0, 0, 0]);
        header
    };

    assert!(with(&sized(1, 1), b"data").is_ok());
    assert!(card::write(&empty, &Card::default()).is_err());
    assert!(card::write(&[&PIXEL[..33], end].concat(), &Card::default()).is_err());
    assert!(with(&sized(1, 1), b"").is_err());
    assert!(with(&sized(0, 1), b"data").is_err());
    assert!(with(&sized(1, 0), b"data").is_err());
    assert!(with(&sized(1, 1)[..12], b"data").is_err());
}
