use serde_json::{Value, json};
use taverne::store::settings::file::Settings;
use taverne::store::settings::tags::{self, Change, Folder, Tag};

use super::{STORED, stored};

/// The settings with `tags` and `tag_map` taken out, which every change here
/// must leave as the fixture holds them.
fn untouched(settings: &Settings) -> Value {
    let mut keys: Value = serde_json::from_str(&settings.render()).expect("the settings are JSON");
    let keys = keys.as_object_mut().expect("an object");
    keys.shift_remove("tags");
    keys.shift_remove("tag_map");
    Value::Object(keys.clone())
}

fn map(settings: &Settings) -> Value {
    Value::Object(tags::map(settings))
}

#[test]
fn reads_the_tags_and_who_carries_them() {
    let settings = stored();
    let found = tags::all(&settings);
    assert_eq!(
        found[1],
        Tag {
            id: "c21e".to_owned(),
            name: "日本語".to_owned(),
            folder: Folder::Open,
            sort_order: None,
            color: String::new(),
            color2: String::new(),
            hidden_on_card: false,
            create_date: None,
        }
    );
    assert_eq!(found[0].folder, Folder::None);
    assert_eq!(
        tags::of(&tags::map(&settings), "d41d8cd98f00b204e9800998ecf8427e"),
        ["8f4b"]
    );
    assert_eq!(
        tags::of(&tags::map(&settings), "Ada.png"),
        Vec::<String>::new()
    );
}

#[test]
fn a_new_tag_goes_last_with_sillytaverns_defaults_and_disturbs_no_other_key() {
    let mut settings = stored();
    let before = untouched(&settings);
    let made = tags::create(&mut settings, "Sci-Fi", 1_700_000_000_000);
    assert_eq!(made.name, "Sci-Fi");
    assert_eq!(made.folder, Folder::None);
    assert_eq!(made.sort_order, Some(1));
    assert_eq!(made.create_date, Some(1_700_000_000_000));
    assert_eq!(made.id.len(), 36);
    assert_eq!(made.id.as_bytes()[14], b'4');
    assert_eq!(tags::all(&settings).len(), 3);
    assert_eq!(tags::all(&settings)[2], made);
    let raw = settings
        .at(&["tags"])
        .and_then(|list| list.get(2))
        .expect("the new tag");
    assert_eq!(raw["filter_state"], "UNDEFINED");
    assert_eq!(untouched(&settings), before);
}

#[test]
fn a_name_taken_without_regard_to_case_answers_the_tag_already_there() {
    let mut settings = stored();
    let found = tags::create(&mut settings, "fantasy", 1);
    assert_eq!(found.id, "8f4b");
    assert_eq!(tags::all(&settings).len(), 2);
}

#[test]
fn changes_keep_the_keys_taverne_does_not_read() {
    let mut settings = stored();
    let change = Change {
        name: Some("High Fantasy".to_owned()),
        folder: Some(Folder::Closed),
        color: Some("#ff0000".to_owned()),
        ..Change::default()
    };
    let changed = tags::change(&mut settings, "8f4b", change).expect("the tag is there");
    assert_eq!(changed.name, "High Fantasy");
    assert_eq!(changed.folder, Folder::Closed);
    assert_eq!(
        settings.at(&["tags"]).and_then(|list| list.get(0)),
        Some(
            &json!({"id": "8f4b", "name": "High Fantasy", "folder_type": "CLOSED", "color": "#ff0000"})
        )
    );
    assert!(tags::change(&mut settings, "nope", Change::default()).is_none());
}

#[test]
fn assigns_in_bulk_once_each_and_takes_off_again() {
    let mut settings = stored();
    let before = untouched(&settings);
    let keys = [
        "Ada.png".to_owned(),
        "d41d8cd98f00b204e9800998ecf8427e".to_owned(),
    ];
    tags::assign(&mut settings, "8f4b", &keys);
    tags::assign(&mut settings, "c21e", &keys[..1]);
    assert_eq!(
        map(&settings),
        json!({"d41d8cd98f00b204e9800998ecf8427e": ["8f4b"], "Ada.png": ["8f4b", "c21e"]})
    );
    tags::unassign(&mut settings, "8f4b", &keys);
    assert_eq!(
        map(&settings),
        json!({"d41d8cd98f00b204e9800998ecf8427e": [], "Ada.png": ["c21e"]})
    );
    assert_eq!(untouched(&settings), before);
}

#[test]
fn deleting_a_tag_takes_it_off_everyone_or_merges_it_into_another() {
    let mut settings = stored();
    tags::assign(&mut settings, "8f4b", &["Ada.png".to_owned()]);
    assert!(tags::remove(&mut settings, "8f4b", Some("c21e")));
    assert_eq!(tags::all(&settings).len(), 1);
    assert_eq!(
        map(&settings),
        json!({"d41d8cd98f00b204e9800998ecf8427e": ["c21e"], "Ada.png": ["c21e"]})
    );
    assert!(tags::remove(&mut settings, "c21e", None));
    assert_eq!(
        map(&settings),
        json!({"d41d8cd98f00b204e9800998ecf8427e": [], "Ada.png": []})
    );
    assert!(!tags::remove(&mut settings, "c21e", None));
}

#[test]
fn a_renamed_character_takes_its_tags_and_a_deleted_one_drops_them() {
    let mut settings = stored();
    tags::assign(&mut settings, "c21e", &["Ada.png".to_owned()]);
    assert!(tags::rename_key(&mut settings, "Ada.png", "Ada1.png"));
    assert_eq!(tags::of(&tags::map(&settings), "Ada1.png"), ["c21e"]);
    assert!(tags::forget_key(&mut settings, "Ada1.png"));
    assert_eq!(
        map(&settings),
        json!({"d41d8cd98f00b204e9800998ecf8427e": ["8f4b"]})
    );
    assert!(!tags::forget_key(&mut settings, "Ada1.png"));
    assert!(!tags::rename_key(&mut settings, "Zed.png", "Zoe.png"));
}

#[test]
fn settings_untouched_by_a_tag_change_write_back_byte_for_byte() {
    let mut settings = stored();
    assert!(!tags::forget_key(&mut settings, "Zed.png"));
    assert_eq!(settings.render(), STORED);
}
