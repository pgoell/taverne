//! A chat completion prompt built through the regex scripts of
//! `golden/settings.json`: the prompt-only ones change the chat and the world
//! info as the prompt reads them, the stored-only one stays out, and the chat
//! file is the same after the turn as before it.

use std::fs;
use std::path::Path;

use serde_json::{Map, Value, json};
use taverne::format::card::Card;
use taverne::format::chat::Chat;
use taverne::prompt::build::chat_completion::settings::Settings as Shape;
use taverne::prompt::build::chat_completion::{Request, build};
use taverne::prompt::build::context::Inputs;
use taverne::prompt::build::context::Kind;
use taverne::prompt::injection::prompts::Prompts;
use taverne::prompt::macros::context::Clock;
use taverne::prompt::regex::scripts::{Character, Scripts, Sources};
use taverne::prompt::tokens::TokenCounter;
use taverne::prompt::world_info::activation::{Activated, Active};
use taverne::store::presets::chat_completion::{ORDER_CHARACTER, Preset};
use taverne::store::settings::file::Settings;
use taverne::store::settings::personas::Position;

fn golden(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/prompt/regex/golden")
        .join(name);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn preset() -> Preset {
    let marker = |identifier: &str| json!({ "identifier": identifier, "name": identifier, "system_prompt": true, "marker": true });
    let enabled = |identifier: &str| json!({ "identifier": identifier, "enabled": true });
    let fields: Map<String, Value> = json!({
        "openai_max_context": 4095,
        "openai_max_tokens": 10,
        "prompts": [
            marker("worldInfoBefore"),
            {
                "identifier": "main",
                "name": "Main Prompt",
                "system_prompt": true,
                "role": "system",
                "content": "Write as {{char}}.",
            },
            marker("chatHistory"),
        ],
        "prompt_order": [{
            "character_id": ORDER_CHARACTER,
            "order": [enabled("worldInfoBefore"), enabled("main"), enabled("chatHistory")],
        }],
    })
    .as_object()
    .expect("an object")
    .clone();
    Preset::from_fields(&fields)
}

fn lore(content: &str, uid: i64) -> Active {
    Active {
        book: "Coast".to_owned(),
        uid,
        content: content.to_owned(),
    }
}

#[test]
fn prompt_only_scripts_change_the_prompt_and_leave_the_chat_file_alone() {
    let folder = std::env::temp_dir().join(format!("taverne-{}-regex-golden", std::process::id()));
    fs::create_dir_all(&folder).expect("the folder is made");
    let file = folder.join("Zoe - 2026-11-29.jsonl");
    fs::write(&file, golden("chat.jsonl")).expect("the chat is written");
    let before = fs::read(&file).expect("the chat reads");

    let chat = Chat::parse(&String::from_utf8(before.clone()).expect("the chat is text"));
    let rendered = chat.render();
    let settings = Settings::parse(&golden("settings.json")).expect("the settings parse");
    let card = Card {
        name: "Zoe".to_owned(),
        ..Card::default()
    };
    let activated = Activated {
        before: vec![lore("Zoe maps the coast.", 1), lore("DROP me", 2)],
        ..Activated::default()
    };
    let inputs = Inputs {
        card: Some(&card),
        persona: None,
        chat: Some(&chat),
        chat_id: "Zoe - 2026-11-29",
        clock: Clock::default(),
        random_seed: 1,
        model: "openai/gpt-4o",
        input: "",
    };
    let context = inputs.context();
    let mut variables = inputs.variables(settings.variables());

    let scripts = Scripts::gather(&Sources {
        settings: &settings,
        character: Some(Character {
            avatar: "Zoe.png",
            card: &card,
        }),
        preset: None,
    });
    let prompt_chat = scripts.prompt_chat(&chat, false, &context, &mut variables, None);
    let prompt_lore = scripts.prompt_world_info(&activated, &context, &mut variables);
    let built = build(Request {
        preset: &preset(),
        chat: &prompt_chat,
        persona_at: Position::Nowhere,
        world_info: Some(&prompt_lore),
        injections: &Prompts::default(),
        settings: &Shape::default(),
        kind: Kind::Normal,
        group: None,
        context: &context,
        variables,
        counter: &TokenCounter::new(),
    });

    let found: Vec<Value> = built
        .messages
        .iter()
        .map(|message| json!({ "role": message.role.as_str(), "text": message.text }))
        .collect();
    let expected: Value = serde_json::from_str(&golden("prompt.json")).expect("the golden parses");
    assert_eq!(Value::Array(found), expected);

    assert_eq!(chat.render(), rendered, "the chat itself changed");
    assert_eq!(fs::read(&file).expect("the chat reads again"), before);
    fs::remove_dir_all(&folder).expect("the folder is removed");
}
