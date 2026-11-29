use std::fs;

use serde_json::{Value, json};
use taverne::store::settings::secrets::{OPENROUTER, Secrets, Service};

use super::Scratch;

/// A `secrets.json` as SillyTavern 1.13.2 and later writes it: two OpenRouter
/// keys, the second active, beside a key of another provider.
const STORED: &str = r#"{
    "api_key_openrouter": [
        {
            "id": "11111111-1111-4111-8111-111111111111",
            "value": "sk-or-first",
            "label": "Unlabeled",
            "active": false
        },
        {
            "id": "22222222-2222-4222-8222-222222222222",
            "value": "sk-or-second",
            "label": "work",
            "active": true
        }
    ],
    "api_key_claude": [
        {
            "id": "33333333-3333-4333-8333-333333333333",
            "value": "sk-ant-other",
            "label": "Unlabeled",
            "active": true
        }
    ],
    "_migrated": []
}"#;

fn written(scratch: &Scratch) -> Value {
    let text = fs::read_to_string(scratch.open().secrets()).expect("secrets.json is there");
    serde_json::from_str(&text).expect("secrets.json is JSON")
}

#[test]
fn reads_the_active_entry() {
    let secrets = Secrets::parse(STORED).expect("parses");

    assert_eq!(secrets.active(OPENROUTER), Some("sk-or-second"));
    assert_eq!(secrets.active("api_key_mistral"), None);
}

#[test]
fn a_folder_without_the_file_has_no_keys() {
    let scratch = Scratch::new("secrets-none");

    let secrets = Secrets::read(&scratch.open()).expect("reads");

    assert_eq!(secrets.active(OPENROUTER), None);
}

#[test]
fn adds_a_key_as_the_only_active_one_and_keeps_every_other_name() {
    let scratch = Scratch::new("secrets-add");
    let data = scratch.open();
    data.write(&data.secrets(), &mut STORED.as_bytes())
        .expect("the fixture is written");

    let mut secrets = Secrets::read(&data).expect("reads");
    secrets.add(OPENROUTER, "sk-or-third", "taverne");
    secrets.save(&data).expect("saves");

    let file = written(&scratch);
    let entries = file[OPENROUTER].as_array().expect("a list");
    assert_eq!(entries.len(), 3);
    assert_eq!(
        entries
            .iter()
            .map(|e| e["active"].clone())
            .collect::<Vec<_>>(),
        [json!(false), json!(false), json!(true)]
    );
    assert_eq!(entries[2]["value"], "sk-or-third");
    assert_eq!(entries[2]["label"], "taverne");
    assert_eq!(entries[2]["id"].as_str().expect("an id").len(), 36);
    let expected: Value = serde_json::from_str(STORED).expect("JSON");
    assert_eq!(file["api_key_claude"], expected["api_key_claude"]);
    assert_eq!(file["_migrated"], json!([]));
    assert_eq!(
        Secrets::read(&data).expect("reads").active(OPENROUTER),
        Some("sk-or-third")
    );
}

#[test]
fn writes_as_sillytavern_does() {
    let mut secrets = Secrets::parse(STORED).expect("parses");
    let scratch = Scratch::new("secrets-format");
    let data = scratch.open();

    secrets.remove_active("api_key_nobody_has");
    secrets.save(&data).expect("saves");

    assert_eq!(fs::read_to_string(data.secrets()).expect("written"), STORED);
}

#[test]
fn removing_the_active_key_makes_the_first_one_left_active() {
    let mut secrets = Secrets::parse(STORED).expect("parses");

    assert!(secrets.remove_active(OPENROUTER));
    assert_eq!(secrets.active(OPENROUTER), Some("sk-or-first"));
    assert!(secrets.remove_active(OPENROUTER));
    assert_eq!(secrets.active(OPENROUTER), None);
    assert!(!secrets.remove_active(OPENROUTER));
}

#[test]
fn removing_the_last_key_takes_the_name_out() {
    let scratch = Scratch::new("secrets-last");
    let data = scratch.open();
    let mut secrets = Secrets::parse(r#"{"api_key_openrouter": "sk-or-flat"}"#).expect("parses");

    secrets.remove_active(OPENROUTER);
    secrets.save(&data).expect("saves");

    assert_eq!(written(&scratch), json!({}));
}

#[test]
fn reads_and_migrates_the_flat_file_of_an_older_sillytavern() {
    let mut secrets =
        Secrets::parse(r#"{"api_key_openrouter": "sk-or-flat", "api_key_claude": "sk-ant"}"#)
            .expect("parses");

    assert_eq!(secrets.active(OPENROUTER), Some("sk-or-flat"));
    secrets.add(OPENROUTER, "sk-or-new", "taverne");
    assert_eq!(secrets.active(OPENROUTER), Some("sk-or-new"));
    assert_eq!(secrets.active("api_key_claude"), Some("sk-ant"));
    secrets.remove_active(OPENROUTER);
    assert_eq!(secrets.active(OPENROUTER), Some("sk-or-flat"));
}

#[test]
fn keys_are_listed_picked_and_removed_by_id() {
    let mut secrets = Secrets::parse(r#"{"api_key_claude": "sk-ant-flat"}"#).expect("parses");
    let claude = &Service::Claude.name();
    secrets.add(claude, "sk-ant-new", "taverne");

    let listed = secrets.list(claude);
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[0].id, listed[0].id.trim());
    assert!(!listed[0].active && listed[1].active);
    assert!(secrets.select(claude, &listed[0].id));
    assert_eq!(secrets.active(claude), Some("sk-ant-flat"));
    assert!(!secrets.select(claude, "no-such-id"));
    assert!(secrets.remove(claude, &listed[0].id));
    assert_eq!(secrets.active(claude), Some("sk-ant-new"));
    assert!(secrets.remove(claude, &listed[1].id));
    assert_eq!(secrets.active(claude), None);
    assert!(secrets.list(claude).is_empty());
}

#[test]
fn a_plain_string_key_is_listed_under_its_name_and_can_be_removed() {
    let mut secrets = Secrets::parse(r#"{"api_key_openrouter": "sk-or-flat"}"#).expect("parses");

    let listed = secrets.list(OPENROUTER);

    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, OPENROUTER);
    assert!(secrets.remove(OPENROUTER, OPENROUTER));
    assert_eq!(secrets.active(OPENROUTER), None);
}

#[test]
fn every_provider_has_its_sillytavern_name() {
    for service in Service::ALL {
        assert_eq!(Service::from_slug(service.slug()), Some(service));
        assert!(&service.name().starts_with("api_key_"));
    }
}
