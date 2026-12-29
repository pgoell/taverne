use std::fs;

use serde_json::{Map, Value, json};
use taverne::store::data_dir::Kind;
use taverne::store::presets::chat_completion::Preset;
use taverne::store::presets::default::{NAME, seed};
use taverne::store::presets::folder::Folder;
use taverne::store::settings::file::Settings;

use crate::{Scratch, file, saved};

const SHIPPED: &str = include_str!("../../src/store/presets/Default.json");

#[test]
fn the_first_run_writes_the_shipped_preset_and_selects_it() {
    let scratch = Scratch::new("seed-fresh");
    let data = scratch.open();

    assert!(seed(&data).expect("the folder is set up"));

    let written = file(&data, Kind::OpenAiSettings, NAME);
    let written_text = String::from_utf8(written).expect("UTF-8");
    assert_eq!(
        written_text,
        SHIPPED
            .strip_suffix('\n')
            .expect("a shipped preset ends in a newline"),
    );

    let fields: Map<String, Value> =
        serde_json::from_str(&written_text).expect("the shipped preset is a JSON object");
    let preset = Preset::from_fields(&fields);
    assert_eq!(preset.prompts.len(), 12);
    assert_eq!(preset.prompt_order.len(), 2);
    assert_eq!(
        preset.prompt("main").expect("main prompt").content,
        "Respond as {{char}} in an ongoing fictional conversation with {{user}}, staying faithful to the established tone, setting, and character details.",
    );
    assert_eq!(preset.to_fields(), fields);

    let settings = Settings::read(&data).expect("settings.json is written");
    assert_eq!(settings.preset(), Some(NAME));
}

#[test]
fn a_folder_with_settings_is_left_as_it_is() {
    let scratch = Scratch::new("seed-settled");
    let data = scratch.open();
    fs::create_dir_all(data.user()).expect("the user folder");
    fs::write(data.settings(), "{\n    \"user_avatar\": \"ada.png\"\n}").expect("settings");

    assert!(!seed(&data).expect("the folder is read"));

    assert_eq!(
        fs::read_to_string(data.settings()).expect("settings.json"),
        "{\n    \"user_avatar\": \"ada.png\"\n}",
    );
    let presets = Folder::new(&data, Kind::OpenAiSettings);
    assert!(presets.names().expect("the presets").is_empty());
}

#[test]
fn a_preset_of_the_shipped_name_is_kept_and_selected() {
    let scratch = Scratch::new("seed-kept");
    let data = scratch.open();
    let presets = Folder::new(&data, Kind::OpenAiSettings);
    saved(&presets, NAME, &[("temperature", json!(0.3))]);

    assert!(seed(&data).expect("the folder is set up"));

    assert_eq!(
        presets.read(NAME).expect("the preset")["temperature"],
        json!(0.3)
    );
    assert_eq!(
        Settings::read(&data).expect("settings.json").preset(),
        Some(NAME)
    );
}
