//! Every text of a prompt has its macros resolved once: a macro that writes a
//! variable writes it once, and what a macro or the world info answered is
//! never read for macros again.

use serde_json::{Value, json};
use taverne::format::card::Card;
use taverne::format::chat::Chat;
use taverne::prompt::build::chat_completion::settings::Settings as Shape;
use taverne::prompt::build::chat_completion::{Built, Request, build};
use taverne::prompt::build::context::{Inputs, Kind};
use taverne::prompt::injection::prompts::{AUTHORS_NOTE, Place, Prompts};
use taverne::prompt::injection::summary::MEMORY;
use taverne::prompt::macros::context::Clock;
use taverne::prompt::tokens::TokenCounter;
use taverne::prompt::world_info::activation::{Activated, Active};
use taverne::store::presets::chat_completion::{ORDER_CHARACTER, Preset};
use taverne::store::settings::personas::{Persona, Position, Role};

const CHAT: &str = concat!(
    r#"{"chat_metadata":{}}"#,
    "\n",
    r#"{"name":"Ada","is_user":true,"mes":"Hello."}"#,
    "\n",
    r#"{"name":"Zoe","is_user":false,"mes":"Say {{incvar::chat}} to {{user}}."}"#,
);

/// A text that counts how often its macros run under `name`.
fn counting(name: &str) -> String {
    format!("{name} {{{{incvar::{name}}}}}")
}

fn preset() -> Preset {
    let marker =
        |identifier: &str| json!({"identifier": identifier, "marker": true, "system_prompt": true});
    let prompt = |identifier: &str| {
        json!({
            "identifier": identifier,
            "system_prompt": true,
            "role": "system",
            "content": counting(identifier),
        })
    };
    let prompts = [
        prompt("main"),
        marker("worldInfoBefore"),
        marker("personaDescription"),
        marker("charDescription"),
        marker("charPersonality"),
        marker("scenario"),
        marker("worldInfoAfter"),
        marker("chatHistory"),
        prompt("jailbreak"),
    ];
    let order: Vec<Value> = prompts
        .iter()
        .map(|prompt| json!({"identifier": prompt["identifier"], "enabled": true}))
        .collect();
    let fields = json!({
        "openai_max_context": 8000,
        "openai_max_tokens": 10,
        "prompts": prompts,
        "prompt_order": [{"character_id": ORDER_CHARACTER, "order": order}],
    });
    Preset::from_fields(fields.as_object().unwrap())
}

fn built(settings: &Shape, place: Place, kind: Kind<'_>) -> Built {
    let card = Card {
        name: "Zoe".to_owned(),
        description: counting("description"),
        personality: counting("personality"),
        scenario: counting("scenario"),
        system_prompt: format!("{} [{{{{original}}}}|{{{{ORIGINAL}}}}]", counting("card")),
        post_history_instructions: counting("after"),
        ..Card::default()
    };
    let persona = Persona {
        name: "Ada".to_owned(),
        description: counting("persona"),
        ..Persona::default()
    };
    let chat = Chat::parse(CHAT);
    let lore = |content: &str| {
        vec![Active {
            book: "lore".to_owned(),
            uid: 0,
            content: content.to_owned(),
        }]
    };
    let found = Activated {
        before: lore("They wrote {{incvar::before}}."),
        after: lore("They wrote {{incvar::behind}}."),
        ..Activated::default()
    };
    let mut raised = Prompts::default();
    raised.set(AUTHORS_NOTE, &counting("note"), place, 0, Role::System);
    raised.set(MEMORY, &counting("memory"), place, 0, Role::System);
    let inputs = Inputs {
        card: Some(&card),
        persona: Some(&persona),
        chat: Some(&chat),
        chat_id: "Zoe",
        clock: Clock::default(),
        random_seed: 1,
        model: "openai/gpt-4o",
        input: "",
    };
    build(Request {
        preset: &preset(),
        chat: &chat,
        persona_at: Position::InPrompt,
        world_info: Some(&found),
        injections: &raised,
        settings,
        kind,
        group: None,
        context: &inputs.context(),
        variables: inputs.variables(None),
        counter: &TokenCounter::new(),
    })
}

#[test]
fn each_text_of_the_prompt_runs_its_macros_once() {
    let pinned = Shape {
        prefix_seed: Some((Clock::default(), 7)),
        ..Shape::default()
    };
    for settings in [Shape::default(), pinned] {
        for place in [Place::InPrompt, Place::BeforePrompt, Place::InChat] {
            let built = built(&settings, place, Kind::Normal);

            let texts: Vec<&str> = built
                .messages
                .iter()
                .map(|message| message.text.as_str())
                .collect();
            for (name, count) in built.variables.chat() {
                assert_eq!(count, 1, "{name} at {place:?}: {texts:#?}");
            }
            for wanted in [
                "card 1 [main 1|]",
                "They wrote {{incvar::before}}.",
                "persona 1",
                "description 1",
                "personality 1",
                "scenario 1",
                "They wrote {{incvar::behind}}.",
                "Say {{incvar::chat}} to {{user}}.",
                "after 1",
            ] {
                assert!(texts.contains(&wanted), "{wanted} at {place:?}: {texts:#?}");
            }
            let note = texts.iter().filter(|text| text.contains("note 1")).count();
            assert_eq!(note, 1, "{place:?}: {texts:#?}");
        }
    }
}

#[test]
fn the_formats_resolve_their_own_macros_and_not_the_lore() {
    let settings = Shape {
        wi_format: "[{{char}} knows: {0}]".to_owned(),
        ..Shape::default()
    };

    let built = built(&settings, Place::InChat, Kind::Normal);

    assert!(
        built
            .messages
            .iter()
            .any(|message| message.text == "[Zoe knows: They wrote {{incvar::before}}.]"),
        "{:?}",
        built.messages
    );
}

#[test]
fn the_continue_nudge_quotes_the_chat_as_it_was_written() {
    let settings = Shape {
        continue_nudge_prompt: "{{char}} {{incvar::nudge}}: {{lastChatMessage}}".to_owned(),
        ..Shape::default()
    };

    let built = built(&settings, Place::InChat, Kind::Continue);

    assert!(
        built
            .messages
            .iter()
            .any(|message| message.text == "Zoe 1: Say {{incvar::chat}} to {{user}}."),
        "{:?}",
        built.messages
    );
    assert!(!built.variables.chat().contains_key("chat"));
}
