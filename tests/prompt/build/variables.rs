//! The whole way round for a caller: load the variables a chat and the
//! settings hold, build a prompt whose prompts write them, and save them back
//! where they came from.

use serde_json::{Map, Value, json};
use taverne::format::card::Card;
use taverne::format::chat::Chat;
use taverne::prompt::build::chat_completion::settings::Settings as Shape;
use taverne::prompt::build::chat_completion::{Request, build};
use taverne::prompt::build::context::Inputs;
use taverne::prompt::build::context::Kind;
use taverne::prompt::injection::prompts::Prompts;
use taverne::prompt::macros::context::Clock;
use taverne::prompt::tokens::TokenCounter;
use taverne::store::presets::chat_completion::{ORDER_CHARACTER, Preset};
use taverne::store::settings::file::Settings;
use taverne::store::settings::personas::Position;

const CHAT: &str = concat!(
    r#"{"chat_metadata":{"variables":{"turn":"1"}}}"#,
    "\n",
    r#"{"name":"Ada","is_user":true,"mes":"Hello."}"#,
);

const SETTINGS: &str = r#"{"extension_settings":{"variables":{"global":{"seen":2}}}}"#;

/// A preset whose main prompt counts the turn in the chat's own store and the
/// chats seen in the global one, and reads both back.
fn preset(max_context: i64) -> Preset {
    let fields: Map<String, Value> = json!({
        "openai_max_context": max_context,
        "openai_max_tokens": 10,
        "prompts": [
            {
                "identifier": "main",
                "name": "Main Prompt",
                "system_prompt": true,
                "role": "system",
                "content": "{{incvar::turn}} of {{addglobalvar::seen::1}}{{getglobalvar::seen}}",
            },
            { "identifier": "chatHistory", "name": "Chat History", "system_prompt": true, "marker": true },
        ],
        "prompt_order": [{
            "character_id": ORDER_CHARACTER,
            "order": [
                { "identifier": "main", "enabled": true },
                { "identifier": "chatHistory", "enabled": true },
            ],
        }],
    })
    .as_object()
    .expect("an object")
    .clone();
    Preset::from_fields(&fields)
}

#[test]
fn a_prompt_that_writes_variables_hands_them_back_to_be_saved() {
    let card = Card {
        name: "Zoe".to_owned(),
        ..Card::default()
    };
    let mut chat = Chat::parse(CHAT);
    let mut settings = Settings::parse(SETTINGS).expect("the settings parse");
    let preset = preset(4095);
    let counter = TokenCounter::new();

    let built = {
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
        let variables = inputs.variables(settings.variables());
        build(Request {
            preset: &preset,
            chat: &chat,
            persona_at: Position::Nowhere,
            world_info: None,
            injections: &Prompts::default(),
            settings: &Shape::default(),
            kind: Kind::Normal,
            in_group: false,
            context: &inputs.context(),
            variables,
            counter: &counter,
        })
    };

    assert_eq!(
        built
            .messages
            .iter()
            .map(|message| message.text.as_str())
            .collect::<Vec<_>>(),
        ["2 of 3", "[Start a new Chat]", "Hello."]
    );

    assert!(chat.set_variables(built.variables.chat()));
    settings.set_variables(built.variables.global());

    assert!(
        chat.render().contains(r#""variables":{"turn":2}"#),
        "{}",
        chat.render()
    );
    assert_eq!(
        Settings::parse(&settings.render())
            .expect("the settings parse again")
            .variables()
            .and_then(|found| found.get("seen").cloned()),
        Some(json!(3))
    );
}

/// A budget too small for the prompts that are never cut: SillyTavern stops
/// at the prompt it runs out on and sends what it has, so the build names it
/// and leaves the rest out.
#[test]
fn a_budget_too_small_for_a_prompt_names_it_and_sends_what_fitted() {
    let card = Card {
        name: "Zoe".to_owned(),
        ..Card::default()
    };
    let chat = Chat::parse(CHAT);
    let preset = preset(20);
    let counter = TokenCounter::new();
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
    let built = build(Request {
        preset: &preset,
        chat: &chat,
        persona_at: Position::Nowhere,
        world_info: None,
        injections: &Prompts::default(),
        settings: &Shape::default(),
        kind: Kind::Normal,
        in_group: false,
        context: &inputs.context(),
        variables: inputs.variables(None),
        counter: &counter,
    });

    assert_eq!(built.exceeded.as_deref(), Some("main"));
    assert_eq!(built.messages, Vec::new());
}
