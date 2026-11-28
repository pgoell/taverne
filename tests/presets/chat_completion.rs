use serde_json::{Map, Value, json};
use taverne::store::data_dir::Kind;
use taverne::store::presets::chat_completion::{
    ORDER_CHARACTER, OrderEntry, Preset, Prompt, PromptOrder,
};
use taverne::store::presets::folder::{Folder, PresetError};

use crate::{Scratch, file, shipped};

/// SillyTavern 1.19.0's `default/content/presets/openai/Default.json`, as the
/// repository ships it
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/default/content/presets/openai/Default.json>).
const SHIPPED: &str = include_str!("openai/Default.json");

fn default_preset() -> Preset {
    let fields: Map<String, Value> =
        serde_json::from_str(SHIPPED).expect("the shipped preset is an object");
    Preset::from_fields(&fields)
}

#[test]
fn writes_the_shipped_chat_completion_preset_back_unchanged() {
    shipped::check("openai", Kind::OpenAiSettings, |read| {
        Preset::from_fields(read).to_fields()
    });
}

#[test]
fn reads_the_samplers_of_the_shipped_preset() {
    let preset = default_preset();
    let fractions = [
        preset.temperature,
        preset.frequency_penalty,
        preset.presence_penalty,
        preset.top_p,
        preset.top_a,
        preset.min_p,
        preset.repetition_penalty,
    ];

    assert_eq!(fractions, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0]);
    assert_eq!(
        [
            preset.top_k,
            preset.openai_max_context,
            preset.openai_max_tokens
        ],
        [0, 4095, 300]
    );
}

#[test]
fn reads_the_prompts_of_the_shipped_preset_and_keeps_its_other_keys() {
    let preset = default_preset();

    assert_eq!(preset.prompts.len(), 12);
    assert_eq!(preset.prompt_order.len(), 2);

    let main = preset.prompt("main").expect("the main prompt");
    assert_eq!(main.name, "Main Prompt");
    assert_eq!(main.role, "system");
    assert!(main.content.starts_with("Write {{char}}'s next reply"));
    assert!(main.system_prompt);
    assert!(!main.marker);

    assert_eq!(preset.unknown["chat_completion_source"], "openai");
    assert_eq!(preset.unknown["new_chat_prompt"], "[Start a new Chat]");
    assert!(!preset.unknown.contains_key("temperature"));
}

#[test]
fn a_prompt_takes_sillytaverns_defaults_for_the_keys_it_leaves_out() {
    let examples = default_preset()
        .prompt("dialogueExamples")
        .expect("the chat examples marker")
        .clone();

    assert_eq!(examples.role, "system");
    assert_eq!(examples.content, "");
    assert_eq!(examples.injection_position, 0);
    assert_eq!(examples.injection_depth, 4);
    assert_eq!(examples.injection_order, 100);
    assert!(!examples.forbid_overrides);
    assert_eq!(
        examples,
        Prompt {
            identifier: "dialogueExamples".to_owned(),
            name: "Chat Examples".to_owned(),
            system_prompt: true,
            marker: true,
            keys: examples.keys.clone(),
            ..Prompt::default()
        }
    );
}

#[test]
fn whether_a_prompt_is_on_comes_from_the_order_for_100001() {
    assert_eq!(ORDER_CHARACTER, 100_001);
    let mut preset = default_preset();

    assert!(preset.is_enabled("nsfw"));
    assert!(!preset.is_enabled("enhanceDefinitions"));

    for list in &mut preset.prompt_order {
        for entry in &mut list.order {
            entry.enabled = list.character_id != ORDER_CHARACTER;
        }
    }

    assert!(!preset.is_enabled("nsfw"));
    assert!(preset.enabled_prompts().is_empty());
}

#[test]
fn the_order_for_100001_wins_over_the_one_for_100000() {
    let preset = default_preset();
    let others: Vec<&str> = preset
        .prompt_order
        .iter()
        .find(|list| list.character_id == 100_000)
        .expect("the order for 100000")
        .order
        .iter()
        .map(|entry| entry.identifier.as_str())
        .collect();

    assert!(!others.contains(&"personaDescription"));
    assert!(preset.is_enabled("personaDescription"));
}

#[test]
fn a_preset_without_an_order_for_100001_sends_nothing() {
    let mut preset = default_preset();
    preset
        .prompt_order
        .retain(|list| list.character_id != ORDER_CHARACTER);

    assert!(preset.order().is_empty());
    assert!(preset.enabled_prompts().is_empty());
    assert!(!preset.is_enabled("main"));
}

#[test]
fn the_prompts_follow_the_order_and_leave_out_what_the_preset_lacks() {
    let mut preset = default_preset();
    preset
        .prompts
        .retain(|prompt| prompt.identifier != "charDescription");

    let sent: Vec<&str> = preset
        .enabled_prompts()
        .iter()
        .map(|prompt| prompt.identifier.as_str())
        .collect();

    assert_eq!(
        sent,
        [
            "main",
            "worldInfoBefore",
            "personaDescription",
            "charPersonality",
            "scenario",
            "nsfw",
            "worldInfoAfter",
            "dialogueExamples",
            "chatHistory",
            "jailbreak",
        ]
    );
}

#[test]
fn a_changed_sampler_leaves_every_other_key_where_it_was() {
    let read: Map<String, Value> =
        serde_json::from_str(SHIPPED).expect("the shipped preset is an object");
    let mut preset = Preset::from_fields(&read);
    preset.temperature = 0.75;

    let back = preset.to_fields();

    assert_eq!(back["temperature"], json!(0.75));
    assert_eq!(back["reverse_proxy"], read["reverse_proxy"]);
    assert_eq!(back["prompts"], read["prompts"]);
    let keys: Vec<&String> = read.keys().collect();
    let same: Vec<&String> = back.keys().collect();
    assert_eq!(same, keys);
}

/// The two shapes a write takes: the preset carries every key taverne knows,
/// as SillyTavern's save endpoint writes the whole settings object, and the
/// prompt carries only what it needs, as SillyTavern's own prompts do.
#[test]
fn a_preset_taverne_built_writes_every_sampler_and_only_the_prompt_keys_it_needs() {
    let preset = Preset {
        temperature: 0.5,
        prompts: vec![Prompt {
            identifier: "main".to_owned(),
            content: "Hi.".to_owned(),
            ..Prompt::default()
        }],
        prompt_order: vec![PromptOrder {
            character_id: ORDER_CHARACTER,
            order: vec![OrderEntry {
                identifier: "main".to_owned(),
                enabled: true,
            }],
        }],
        ..Preset::default()
    };

    assert_eq!(
        Value::Object(preset.to_fields()),
        json!({
            "temperature": 0.5,
            "frequency_penalty": 0,
            "presence_penalty": 0,
            "top_p": 1,
            "top_k": 0,
            "top_a": 0,
            "min_p": 0,
            "repetition_penalty": 1,
            "openai_max_context": 4095,
            "openai_max_tokens": 300,
            "prompts": [{ "identifier": "main", "content": "Hi." }],
            "prompt_order": [{
                "character_id": 100001,
                "order": [{ "identifier": "main", "enabled": true }],
            }],
        })
    );
}

#[test]
fn lists_saves_renames_and_deletes_the_presets_of_openai_settings() {
    let scratch = Scratch::new("openai");
    let data = scratch.open();
    let folder = Folder::new(&data, Kind::OpenAiSettings);

    assert!(folder.names().expect("an empty folder").is_empty());

    folder
        .save("Default", &default_preset().to_fields())
        .expect("the preset is written");
    folder
        .save("Mine", &Preset::default().to_fields())
        .expect("the preset is written");

    assert_eq!(folder.names().expect("the names"), ["Default", "Mine"]);
    assert_eq!(
        Preset::from_fields(&folder.read("Default").expect("the preset"))
            .prompts
            .len(),
        12
    );

    folder.rename("Mine", "Yours").expect("the preset moves");

    assert_eq!(folder.names().expect("the names"), ["Default", "Yours"]);
    assert!(matches!(
        folder.rename("Yours", "Default"),
        Err(PresetError::Taken(_))
    ));

    folder.delete("Yours").expect("the preset goes");

    assert_eq!(folder.names().expect("the names"), ["Default"]);
    assert!(matches!(
        folder.delete("Yours"),
        Err(PresetError::Missing(_))
    ));
}

#[test]
fn a_saved_preset_keeps_whole_samplers_whole() {
    let scratch = Scratch::new("whole");
    let data = scratch.open();
    let folder = Folder::new(&data, Kind::OpenAiSettings);

    folder
        .save("Fresh", &Preset::default().to_fields())
        .expect("the preset is written");

    let bytes =
        String::from_utf8(file(&data, Kind::OpenAiSettings, "Fresh")).expect("the file is text");
    assert_eq!(Preset::default().temperature, 1.0);
    assert!(
        bytes.contains("\"temperature\": 1,"),
        "a whole temperature is written with a fraction:\n{bytes}"
    );
}
