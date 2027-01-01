//! Deterministic property-style round-trip and safety tests for formats and stores.

use std::fs;
use std::io::{Cursor, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Map, Value, json};
use taverne::format::card::{self, Card, charx};
use taverne::format::chat::{Chat, Timestamp};
use taverne::format::import::{Names, Source, convert};
use taverne::format::lorebook;
use taverne::format::picture::{self, Crop};
use taverne::format::quick_reply::Set;
use taverne::store::chats::{Chats, Overwrite};
use taverne::store::data_dir::{DataDir, Kind};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

const PIXEL: &[u8] = include_bytes!("card/pixel.png");
const NOW: Timestamp = Timestamp::from_unix_millis(1_767_603_900_000);

struct Rng {
    state: u64,
}

impl Rng {
    fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self
            .state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.state
    }

    fn range(&mut self, upper: usize) -> usize {
        usize::try_from(self.next_u64() >> 32).unwrap_or_default() % upper
    }

    fn flag(&mut self) -> bool {
        (self.next_u64() & 1) == 1
    }

    fn text(&mut self, max_len: usize) -> String {
        const ALPHABET: &[&str] = &[
            "a", "b", "Z", "0", " ", "-", "_", ".", "!", "é", "日", "😀", "\"", "\\", "\n", "\t",
        ];
        let len = self.range(max_len + 1);
        let mut out = String::new();
        for _ in 0..len {
            out.push_str(ALPHABET[self.range(ALPHABET.len())]);
        }
        out
    }

    fn json_value(&mut self, depth: usize) -> Value {
        let pick = if depth == 0 {
            self.range(4)
        } else {
            self.range(6)
        };
        match pick {
            0 => Value::Null,
            1 => Value::Bool(self.flag()),
            2 => Value::from(i64::try_from(self.range(200)).unwrap_or(0) - 100),
            3 => Value::String(self.text(12)),
            4 => {
                let len = self.range(4);
                Value::Array((0..len).map(|_| self.json_value(depth - 1)).collect())
            }
            _ => {
                let len = self.range(4);
                let mut map = Map::new();
                for idx in 0..len {
                    map.insert(format!("k_{idx}"), self.json_value(depth - 1));
                }
                Value::Object(map)
            }
        }
    }
}

struct Scratch {
    root: PathBuf,
    data: DataDir,
}

impl Scratch {
    fn new(label: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("taverne-props-{}-{label}-{id}", std::process::id()));
        drop(fs::remove_dir_all(&root));
        fs::create_dir_all(&root).expect("scratch dir");
        let data = DataDir::open(&root).expect("data dir");
        Self { root, data }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.root));
    }
}

fn build_v2_or_v3_data(
    rng: &mut Rng,
    case: usize,
    version: usize,
    desc: &str,
    dp_val: Value,
    ext_val: Value,
    data_val: Value,
) -> Value {
    let mut dp = Map::new();
    dp.insert("prompt".to_owned(), Value::String(rng.text(12)));
    dp.insert(
        "depth".to_owned(),
        Value::from(i64::try_from(rng.range(10)).unwrap_or(0)),
    );
    dp.insert("role".to_owned(), Value::String("system".to_owned()));
    dp.insert(format!("x_dp_{case}"), dp_val);

    let mut data_ext = Map::new();
    data_ext.insert("fav".to_owned(), Value::Bool(rng.flag()));
    data_ext.insert("world".to_owned(), Value::String(rng.text(10)));
    data_ext.insert("depth_prompt".to_owned(), Value::Object(dp));
    data_ext.insert(format!("x_data_ext_{case}"), ext_val);

    let mut data = Map::new();
    data.insert("name".to_owned(), Value::String(format!("Char_{case}")));
    let data_desc = if rng.flag() {
        Value::from(case)
    } else {
        Value::String(desc.to_owned())
    };
    data.insert("description".to_owned(), data_desc);
    if version == 2 && rng.flag() {
        data.insert("nickname".to_owned(), Value::String(rng.text(10)));
    }
    data.insert("extensions".to_owned(), Value::Object(data_ext));
    data.insert(format!("x_data_{case}"), data_val);
    Value::Object(data)
}

#[test]
fn property_randomized_cards_round_trip_without_losing_nested_unknown_fields() {
    let mut rng = Rng::new(0xC0DE_5EED_0001);
    for case in 0..300 {
        let version = rng.range(3);
        let top_val = rng.json_value(2);
        let data_val = rng.json_value(2);
        let top_ext_val = rng.json_value(2);
        let data_ext_val = rng.json_value(2);
        let dp_val = rng.json_value(2);
        let desc = rng.text(24);
        let mut raw = json!({
            "name": format!("Char_{case}"),
            "description": desc,
            "personality": rng.text(16),
            "scenario": rng.text(16),
            "first_mes": rng.text(20),
            "mes_example": rng.text(12),
            "tags": [rng.text(8), rng.text(8)],
            format!("x_top_{case}"): top_val.clone(),
        });
        if version >= 1 {
            raw["extensions"] = json!({ format!("x_top_ext_{case}"): top_ext_val.clone() });
            raw["spec"] = Value::String(if version == 2 {
                "chara_card_v3".to_owned()
            } else {
                "chara_card_v2".to_owned()
            });
            raw["data"] = build_v2_or_v3_data(
                &mut rng,
                case,
                version,
                &desc,
                dp_val.clone(),
                data_ext_val.clone(),
                data_val.clone(),
            );
        }

        let parsed = Card::from_value(&raw);
        assert_eq!(parsed.description, desc, "case {case} fallback");
        let written = card::write(PIXEL, &parsed).expect("write png");
        let back = card::read(&written).expect("read png");
        assert_eq!(back, parsed, "case {case} round-trip");
        assert_eq!(back.unknown[&format!("x_top_{case}")], top_val);
        if version >= 1 {
            assert_eq!(back.unknown_data[&format!("x_data_{case}")], data_val);
            assert_eq!(
                back.extensions.unknown[&format!("x_top_ext_{case}")],
                top_ext_val
            );
            assert_eq!(
                back.extensions.unknown[&format!("x_data_ext_{case}")],
                data_ext_val
            );
            assert_eq!(
                back.extensions.depth_prompt.unknown[&format!("x_dp_{case}")],
                dp_val
            );
        }

        let mut bad_patch = Map::new();
        bad_patch.insert("extensions".to_owned(), Value::Bool(false));
        assert!(card::validate_patch(&bad_patch).is_err());
        assert_eq!(parsed.apply_patch(bad_patch).extensions, parsed.extensions);
    }
}

fn generate_random_chat(rng: &mut Rng, case: usize) -> String {
    let mut lines = Vec::new();
    let meta_val = rng.json_value(2);
    lines.push(
        json!({
            "user_name": "unused",
            "character_name": "unused",
            "chat_metadata": {"integrity": format!("id-{case}"), "tainted": true, "x_meta": meta_val}
        })
        .to_string(),
    );
    let msg_count = 1 + rng.range(6);
    for m in 0..msg_count {
        let swipe_count = 1 + rng.range(5);
        let swipes: Vec<Value> = (0..swipe_count)
            .map(|_| Value::String(rng.text(14)))
            .collect();
        let bad_swipe_id = match rng.range(6) {
            0 => json!(-5),
            1 => json!(swipe_count + 10),
            2 => json!(1.5),
            3 => json!("bad"),
            4 => json!(u64::MAX),
            _ => json!(rng.range(swipe_count)),
        };
        let mut msg = Map::new();
        msg.insert("name".to_owned(), Value::String(format!("Ada_{m}")));
        msg.insert("is_user".to_owned(), Value::Bool(false));
        msg.insert("mes".to_owned(), swipes[0].clone());
        msg.insert("swipes".to_owned(), Value::Array(swipes));
        msg.insert("swipe_id".to_owned(), bad_swipe_id);
        msg.insert(format!("x_msg_{m}"), rng.json_value(1));
        lines.push(Value::Object(msg).to_string());
    }
    lines.join("\n")
}

fn check_corrupt_chat_refused(
    scratch: &Scratch,
    chats: &Chats,
    rng: &mut Rng,
    case: usize,
    clean: &str,
) {
    let payload: Vec<u8> = match rng.range(4) {
        0 => format!("{clean}\n{{broken json").into_bytes(),
        1 => format!("not json\n{clean}").into_bytes(),
        2 => format!("{clean}\nnull").into_bytes(),
        _ => {
            let mut raw = clean.as_bytes().to_vec();
            raw.extend_from_slice(b"\n\xff\xfe");
            raw
        }
    };
    let name = format!("corrupt_{case}");
    let path = scratch
        .data
        .file(Kind::Chats, &["Ada", &format!("{name}.jsonl")])
        .unwrap();
    scratch.data.write(&path, &mut &payload[..]).unwrap();
    let opened = chats.open("Ada", &name).expect("read-only open works");
    assert!(
        chats
            .set_metadata("Ada", &name, "k", Some(json!(1)))
            .is_err()
    );
    assert!(
        chats
            .save("Ada", &name, &opened.chat, Overwrite::Checked, NOW)
            .is_err()
    );
    assert_eq!(fs::read(&path).unwrap(), payload);
}

#[test]
fn property_randomized_chats_swipes_and_corrupt_mutations() {
    let mut rng = Rng::new(0xC4A7_5EED_0002);
    let scratch = Scratch::new("chat-props");
    let chats = Chats::new(scratch.data.clone());

    for case in 0..250 {
        let clean = generate_random_chat(&mut rng, case);
        let mut strict = Chat::parse_strict(&clean).expect("valid chat parses strictly");
        assert_eq!(strict.render(), clean, "case {case} lossless render");

        let target = rng.range(strict.len());
        let shown = strict.message(target).unwrap().shown_swipe().unwrap();
        let edited = format!("edited-{case}");
        assert!(strict.edit(target, &edited));
        assert_eq!(
            strict.message(target).unwrap().swipe(shown),
            Some(edited.as_str())
        );
        let count = strict.message(target).unwrap().swipe_count();
        if count > 1 {
            assert!(strict.pick_swipe(target, (shown + 1) % count));
            assert!(strict.pick_swipe(target, shown));
            assert_eq!(strict.message(target).unwrap().text(), edited);
        }
        if case < 60 {
            check_corrupt_chat_refused(&scratch, &chats, &mut rng, case, &clean);
        }
    }
}

#[test]
fn property_bounded_pictures_and_crops() {
    let mut rng = Rng::new(0xB00D_5EED_0003);
    for case in 0..80 {
        let w = u32::try_from(1 + rng.range(64)).unwrap_or(1);
        let h = u32::try_from(1 + rng.range(64)).unwrap_or(1);
        let mut raw_png = Cursor::new(Vec::new());
        image::RgbImage::from_pixel(w, h, image::Rgb([12, 34, 56]))
            .write_to(&mut raw_png, image::ImageFormat::Png)
            .unwrap();
        let bytes = raw_png.into_inner();
        assert!(picture::as_png(&bytes, None).is_ok());

        let x = u32::try_from(rng.range(usize::try_from(w).unwrap())).unwrap_or(0);
        let y = u32::try_from(rng.range(usize::try_from(h).unwrap())).unwrap_or(0);
        let cw = u32::try_from(1 + rng.range(usize::try_from(w - x).unwrap())).unwrap_or(1);
        let ch = u32::try_from(1 + rng.range(usize::try_from(h - y).unwrap())).unwrap_or(1);
        let resize = rng.flag();
        let out = picture::as_png(
            &bytes,
            Some(Crop {
                x,
                y,
                width: cw,
                height: ch,
                resize,
            }),
        )
        .expect("valid crop");
        let img = image::load_from_memory(&out).unwrap();
        let expected = if resize { (512, 768) } else { (cw, ch) };
        assert_eq!((img.width(), img.height()), expected, "crop case {case}");

        let bad_crop = picture::as_png(
            &bytes,
            Some(Crop {
                x,
                y,
                width: w - x + 1,
                height: ch,
                resize: false,
            }),
        );
        assert!(bad_crop.is_err(), "out-of-bounds crop must fail");
    }
}

#[test]
fn property_quick_replies_lorebooks_archives_and_kobold() {
    let mut rng = Rng::new(0xB00D_5EED_0004);
    for case in 0..80 {
        let mut fields = Map::new();
        match rng.range(3) {
            0 => {
                fields.insert("version".to_owned(), json!(2));
            }
            1 => {
                fields.insert("version".to_owned(), json!(2.0));
            }
            _ => {}
        }
        let extra_val = rng.json_value(2);
        fields.insert("name".to_owned(), Value::String(format!("Set_{case}")));
        fields.insert("x_keep".to_owned(), extra_val.clone());
        fields.insert(
            "qrList".to_owned(),
            json!([{"id": 1, "label": format!("L{case}"), "message": "/echo ok"}]),
        );
        let parsed = Set::from_fields(&fields);
        assert_eq!(parsed.replies.len(), 1, "qr case {case}");
        assert_eq!(parsed.to_fields()["x_keep"], extra_val);
    }

    for case in 0..50 {
        let valid_book = if rng.flag() {
            json!({"entries": [{"keys": ["a"], "content": format!("c{case}"), "enabled": true}]})
        } else {
            json!({"entries": {"0": {"keys": ["a"], "content": format!("c{case}"), "enabled": true}}})
        };
        assert!(lorebook::from_character_book(&valid_book).is_ok());

        let invalid_entries = match rng.range(4) {
            0 => json!({"entries": false}),
            1 => json!({"entries": "bad"}),
            2 => json!({"entries": 123}),
            _ => json!({}),
        };
        assert!(lorebook::from_character_book(&invalid_entries).is_err());
    }

    for case in 0..20 {
        let count = 1 + rng.range(20);
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let mut assets = Vec::new();
        for idx in 0..count {
            let path = format!("assets/e{idx}.png");
            assets.push(json!({
                "type": "emotion",
                "uri": format!("embeded://{path}"),
                "name": format!("mood_{idx}"),
                "ext": "png",
            }));
            writer
                .start_file(&path, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(PIXEL).unwrap();
        }
        let card = json!({
            "spec": "chara_card_v3",
            "data": {"name": format!("Arc_{case}"), "assets": assets}
        });
        writer
            .start_file("card.json", SimpleFileOptions::default())
            .unwrap();
        writer.write_all(card.to_string().as_bytes()).unwrap();
        let archive = writer.finish().unwrap().into_inner();
        assert_eq!(
            charx::read(&archive).expect("valid charx").assets.len(),
            count
        );
    }

    let small_kobold = json!({
        "savedsettings": {"chatname": "U", "chatopponent": "C"},
        "actions": ["{{[INPUT]}}hi", "{{[OUTPUT]}}hello"],
    });
    assert!(
        convert(
            &small_kobold.to_string(),
            Source::Json,
            Names {
                user: "U",
                character: "C",
            },
            NOW,
        )
        .is_ok()
    );
}
