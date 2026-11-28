use serde_json::json;
use taverne::prompt::template::context::preset::{Position, Preset, Role};

use super::{fixture, read, report};

/// The presets SillyTavern 1.19.0 ships, by file name.
fn shipped() -> Vec<String> {
    let folder = fixture("presets");
    let mut names: Vec<String> = std::fs::read_dir(&folder)
        .unwrap_or_else(|why| panic!("{}: {why}", folder.display()))
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn every_shipped_preset_writes_back_unchanged() {
    let names = shipped();
    assert_eq!(names.len(), 34, "{names:?}");
    let wrong: Vec<String> = names
        .iter()
        .filter_map(|name| {
            let text = read(&format!("presets/{name}"));
            match Preset::parse(&text) {
                Err(why) => Some(format!("{name}: {why}")),
                Ok(preset) => {
                    let back = preset.to_json();
                    (back != text).then(|| format!("{name}:\n  want {text:?}\n  got  {back:?}"))
                }
            }
        })
        .collect();
    report(&wrong, names.len());
}

#[test]
fn the_default_preset_reads_every_setting() {
    let preset = Preset::parse(&read("presets/Default.json")).unwrap();
    let settings = preset.settings();
    assert_eq!(settings.name, "Default");
    assert!(settings.story_string.starts_with("{{#if anchorBefore}}"));
    assert!(settings.story_string.ends_with("{{trim}}"));
    assert_eq!(settings.example_separator, "***");
    assert_eq!(settings.chat_start, "***");
    assert!(!settings.use_stop_strings);
    assert!(settings.names_as_stop_strings);
    assert_eq!(settings.position, Position::InPrompt);
    assert_eq!(settings.depth, 1);
    assert_eq!(settings.role, Role::System);
    assert!(settings.always_force_name2);
    assert!(!settings.trim_sentences);
    assert!(!settings.single_line);
}

#[test]
fn a_position_and_a_role_read_as_sillytavern_numbers_them() {
    let rows = [
        (-1, Position::Nowhere),
        (0, Position::InPrompt),
        (1, Position::InChat),
        (2, Position::BeforePrompt),
    ];
    for (number, want) in rows {
        let text = json!({ "story_string_position": number }).to_string();
        let preset = Preset::parse(&text).unwrap();
        assert_eq!(preset.settings().position, want, "{number}");
    }
    let roles = [(0, Role::System), (1, Role::User), (2, Role::Assistant)];
    for (number, want) in roles {
        let text = json!({ "story_string_role": number }).to_string();
        let preset = Preset::parse(&text).unwrap();
        assert_eq!(preset.settings().role, want, "{number}");
    }
}

#[test]
fn a_key_the_file_leaves_out_reads_as_sillytaverns_fallback() {
    let preset = Preset::parse("{}").unwrap();
    let settings = preset.settings();
    assert_eq!(settings.story_string, "");
    assert_eq!(settings.position, Position::InPrompt);
    assert_eq!(settings.role, Role::System);
    assert_eq!(settings.depth, 1);
    assert!(!settings.always_force_name2);
}

#[test]
fn an_unknown_key_survives_the_round_trip() {
    let text = "{\n    \"name\": \"Mine\",\n    \"mine\": {\n        \"deep\": [\n            1,\n            \"two\\nlines\"\n        ]\n    }\n}\n";
    let preset = Preset::parse(text).unwrap();
    assert_eq!(preset.settings().name, "Mine");
    assert_eq!(preset.to_json(), text);
}

#[test]
fn a_setting_of_the_wrong_shape_is_an_error_that_names_the_key() {
    let rows = [
        (json!({ "story_string": 7 }), "story_string"),
        (json!({ "single_line": "yes" }), "single_line"),
        (json!({ "story_string_depth": 1.5 }), "story_string_depth"),
        (json!({ "story_string_depth": -1 }), "story_string_depth"),
    ];
    for (value, key) in rows {
        let why = Preset::parse(&value.to_string()).unwrap_err().to_string();
        assert!(why.contains(key), "{value}: {why}");
    }
    for value in [
        json!({ "story_string_position": 3 }),
        json!({ "story_string_role": 9 }),
    ] {
        Preset::parse(&value.to_string()).unwrap_err();
    }
    Preset::parse("[]").unwrap_err();
    Preset::parse("not json").unwrap_err();
}
