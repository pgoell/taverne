use std::fs;

use serde::Serialize;
use serde_json::Value;
use serde_json::ser::{PrettyFormatter, Serializer};
use taverne::prompt::template::instruct::{Instruct, Names};

use crate::{files, report};

/// SillyTavern writes a preset with `JSON.stringify(preset, null, 4)` and a
/// trailing newline, so a round trip has to match that formatting to compare
/// bytes.
fn write(value: &Value) -> Vec<u8> {
    let mut out = Vec::new();
    let mut into = Serializer::with_formatter(&mut out, PrettyFormatter::with_indent(b"    "));
    value.serialize(&mut into).expect("serializing a preset");
    out.push(b'\n');
    out
}

#[test]
fn every_shipped_preset_writes_back_byte_for_byte() {
    let found = files();
    assert_eq!(
        found.len(),
        38,
        "SillyTavern 1.19.0 ships 38 instruct presets"
    );
    let wrong: Vec<String> = found
        .iter()
        .filter_map(|path| {
            let raw = fs::read(path).expect("reading a preset");
            let parsed: Value = serde_json::from_slice(&raw).expect("parsing a preset");
            let back = write(&Instruct::from_value(&parsed).to_value());
            (back != raw).then(|| {
                format!(
                    "{}\n  want {:?}\n  got  {:?}",
                    path.display(),
                    String::from_utf8_lossy(&raw),
                    String::from_utf8_lossy(&back),
                )
            })
        })
        .collect();
    report(wrong, found.len());
}

#[test]
fn a_key_taverne_does_not_know_keeps_its_place() {
    let raw: Value = serde_json::from_str(
        r#"{"input_sequence":"a","from_a_later_release":{"deep":[1]},"wrap":true}"#,
    )
    .expect("the fixture");
    let template = Instruct::from_value(&raw);
    assert_eq!(template.input_sequence, "a");
    let written = template.to_value();
    let keys: Vec<&String> = written.as_object().expect("an object").keys().collect();
    assert_eq!(keys[0], "input_sequence");
    assert_eq!(keys[1], "from_a_later_release");
    assert_eq!(keys[2], "wrap");
    assert_eq!(
        keys.len(),
        24,
        "the 23 keys taverne knows, and the one it does not"
    );
}

#[test]
fn a_template_taverne_built_writes_every_key_it_knows() {
    let written = Instruct::default().to_value();
    let fields = written.as_object().expect("an object");
    assert_eq!(fields.len(), 23);
    assert_eq!(
        fields.keys().next().expect("the first key"),
        "input_sequence"
    );
    assert_eq!(fields["names_behavior"], Value::from("force"));
    assert_eq!(fields["sequences_as_stop_strings"], Value::from(true));
    assert_eq!(fields["wrap"], Value::from(false));
}

#[test]
fn the_defaults_follow_migrate_instruct_mode_settings() {
    let template = Instruct::from_value(&serde_json::json!({}));
    assert_eq!(template.names_behavior, Names::Force);
    assert!(template.sequences_as_stop_strings);
    assert!(!template.wrap);
    assert!(!template.r#macro);
    assert!(!template.system_same_as_user);
    assert!(!template.skip_examples);
    assert_eq!(template.input_sequence, "");
}

#[test]
fn the_keys_migrate_instruct_mode_settings_renamed_still_read() {
    let old = serde_json::json!({
        "separator_sequence": "\n\n",
        "names": false,
        "names_force_groups": true,
    });
    let template = Instruct::from_value(&old);
    assert_eq!(template.output_suffix, "\n\n");
    assert_eq!(template.names_behavior, Names::Force);

    let named = Instruct::from_value(&serde_json::json!({ "names": true }));
    assert_eq!(named.names_behavior, Names::Always);
    let unnamed =
        Instruct::from_value(&serde_json::json!({ "names": false, "names_force_groups": false }));
    assert_eq!(unnamed.names_behavior, Names::None);
}

#[test]
fn output_suffix_wins_over_the_name_it_replaced() {
    let both = serde_json::json!({ "output_suffix": "new", "separator_sequence": "old" });
    assert_eq!(Instruct::from_value(&both).output_suffix, "new");
}

#[test]
fn a_names_behavior_taverne_does_not_know_names_nobody() {
    let odd = serde_json::json!({ "names_behavior": "sometimes" });
    assert_eq!(Instruct::from_value(&odd).names_behavior, Names::None);
}
