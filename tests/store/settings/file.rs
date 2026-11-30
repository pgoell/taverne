use std::fs;

use serde_json::{Map, Value, json};
use taverne::prompt::macros::context::Rules;
use taverne::store::settings::file::{Settings, SettingsError};

use super::{STORED, Scratch, stored};

#[test]
fn reads_the_active_chat_completion_preset() {
    assert_eq!(stored().preset(), Some("Default"));
}

#[test]
fn changes_the_preset_and_leaves_every_other_key() {
    let mut settings = stored();

    settings.set_preset("Mistral");

    assert_eq!(settings.preset(), Some("Mistral"));
    assert_eq!(
        settings.render(),
        STORED.replace(
            "\"preset_settings_openai\": \"Default\"",
            "\"preset_settings_openai\": \"Mistral\"",
        )
    );
}

#[test]
fn writes_the_file_back_byte_for_byte() {
    let scratch = Scratch::new("settings");
    let data = scratch.open();
    data.write(&data.settings(), &mut STORED.as_bytes())
        .expect("a write");

    let settings = Settings::read(&data).expect("the settings read");
    settings.save(&data).expect("the settings save");

    assert_eq!(
        fs::read_to_string(data.settings()).expect("the file reads"),
        STORED
    );
}

#[test]
fn makes_the_keys_a_path_crosses() {
    let mut settings = stored();

    settings.set(&["ui", "taverne", "picked"], json!(["ada.png"]));

    let kept = STORED
        .strip_suffix("\n}")
        .expect("the fixture ends in a closing brace");
    assert_eq!(
        settings.render(),
        format!(
            "{kept},\n    \"ui\": {{\n        \"taverne\": {{\n            \"picked\": [\n                \"ada.png\"\n            ]\n        }}\n    }}\n}}"
        )
    );
}

#[test]
fn refuses_settings_that_are_no_object() {
    assert!(matches!(
        Settings::parse("[1, 2]"),
        Err(SettingsError::NotAnObject)
    ));
    assert!(matches!(
        Settings::parse("{\"user_avatar\":"),
        Err(SettingsError::Json(_))
    ));
}

#[test]
fn reads_the_variables_every_chat_shares() {
    let settings = stored();

    let variables = settings.variables().expect("the fixture holds variables");

    assert_eq!(variables.get("mood").expect("mood"), "calm");
    assert_eq!(variables.get("turns").expect("turns"), &json!(2));
}

#[test]
fn writes_the_variables_back_and_leaves_every_other_key() {
    let mut settings = stored();
    let mut variables = settings.variables().cloned().expect("the variables");
    variables.insert("mood".to_owned(), json!("warm"));

    settings.set_variables(&variables);

    assert_eq!(
        settings.render(),
        STORED.replace("\"mood\": \"calm\"", "\"mood\": \"warm\"")
    );
}

#[test]
fn settings_without_variables_hold_none_until_they_are_written() {
    let mut settings = Settings::parse("{}").expect("empty settings parse");
    assert!(settings.variables().is_none());

    let mut variables = Map::new();
    variables.insert("mood".to_owned(), json!("warm"));
    settings.set_variables(&variables);

    assert_eq!(
        settings.render(),
        "{\n    \"extension_settings\": {\n        \"variables\": {\n            \"global\": {\n                \"mood\": \"warm\"\n            }\n        }\n    }\n}"
    );
}

#[test]
fn settings_that_say_nothing_about_the_macro_engine_get_the_current_one() {
    let settings = Settings::parse("{}").expect("empty settings parse");
    assert_eq!(settings.macro_rules(), Rules::Current);
    assert_eq!(stored().macro_rules(), Rules::Current);
}

#[test]
fn the_macro_engine_switch_reads_and_writes_the_key_sillytavern_holds_it_in() {
    let mut settings = Settings::parse("{}").expect("empty settings parse");

    settings.set_macro_rules(Rules::Legacy);

    assert_eq!(settings.macro_rules(), Rules::Legacy);
    assert_eq!(
        settings.render(),
        "{\n    \"power_user\": {\n        \"experimental_macro_engine\": false\n    }\n}"
    );

    settings.set_macro_rules(Rules::Current);
    assert_eq!(settings.macro_rules(), Rules::Current);
}

#[test]
fn settings_whose_macro_engine_key_is_no_boolean_get_the_current_engine() {
    let settings = Settings::parse(r#"{"power_user":{"experimental_macro_engine":"yes"}}"#)
        .expect("the settings parse");
    assert_eq!(settings.macro_rules(), Rules::Current);
}

#[test]
fn changes_that_overlap_each_keep_their_key() {
    let scratch = Scratch::new("settings-overlap");
    let data = scratch.open();
    data.write(&data.settings(), &mut STORED.as_bytes())
        .expect("a write");

    std::thread::scope(|threads| {
        for turn in 0..16 {
            let data = &data;
            threads.spawn(move || {
                Settings::change(data, |settings| {
                    settings.set(&["overlap", &turn.to_string()], json!(turn));
                    Ok::<_, SettingsError>(())
                })
                .expect("the change is written");
            });
        }
    });

    let settings = Settings::read(&data).expect("the settings read");
    let written = settings.at(&["overlap"]).and_then(|keys| keys.as_object());
    assert_eq!(written.map(Map::len), Some(16));
    assert_eq!(settings.preset(), Some("Default"));
}

#[test]
fn a_change_that_changes_nothing_writes_nothing() {
    let scratch = Scratch::new("settings-unchanged");
    let data = scratch.open();
    let unformatted = "{\"user_avatar\":\"ada.png\"}";
    data.write(&data.settings(), &mut unformatted.as_bytes())
        .expect("a write");

    Settings::change(&data, |_| Ok::<_, SettingsError>(())).expect("the change runs");

    assert_eq!(fs::read_to_string(data.settings()).unwrap(), unformatted);
}

#[test]
fn a_merge_keeps_the_keys_it_does_not_name_and_goes_one_key_deeper() {
    let mut settings = Settings::parse(
        r#"{"extension_settings": {"tts": {
            "enabled": false,
            "narrate_user": true,
            "ElevenLabs": {"voiceMap": {"Ada": "Rachel"}},
            "System": {"rate": 1.0, "pitch": 1.0, "voiceMap": {"Ada": "Alice"}}
        }}}"#,
    )
    .expect("the settings parse");
    let Value::Object(changed) = json!({
        "enabled": true,
        "System": {"rate": 1.4, "voiceMap": {"Bob": "Daniel"}},
    }) else {
        unreachable!("the change is an object")
    };

    settings.merge_at(&["extension_settings", "tts"], changed);

    assert_eq!(
        settings.at(&["extension_settings", "tts"]),
        Some(&json!({
            "enabled": true,
            "narrate_user": true,
            "ElevenLabs": {"voiceMap": {"Ada": "Rachel"}},
            "System": {"rate": 1.4, "pitch": 1.0, "voiceMap": {"Bob": "Daniel"}},
        })),
        "a key the change leaves out stays, an object one key down is merged, and what is under that is replaced whole"
    );
}

#[test]
fn a_merge_into_a_path_that_names_nothing_writes_the_fields_it_was_given() {
    let mut settings = Settings::parse("{}").expect("the settings parse");
    let Value::Object(changed) = json!({"api": 2}) else {
        unreachable!("the change is an object")
    };

    settings.merge_at(&["extension_settings", "expressions"], changed);

    assert_eq!(
        settings.at(&["extension_settings", "expressions"]),
        Some(&json!({"api": 2}))
    );
}
