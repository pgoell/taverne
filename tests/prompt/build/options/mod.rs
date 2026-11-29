//! Each chat completion preset option beyond the prompt list, turned on, and
//! what it changes in the built messages or in the request.

mod processing;
mod prompt;
mod request;

use serde_json::{Map, Value, json};
use taverne::format::card::Card;
use taverne::format::chat::Chat;
use taverne::prompt::build::chat_completion::message::Message;
use taverne::prompt::build::chat_completion::settings::Settings;
use taverne::prompt::build::chat_completion::{Request, build};
use taverne::prompt::build::context::Inputs;
use taverne::prompt::build::context::Kind;
use taverne::prompt::injection::prompts::Prompts;
use taverne::prompt::macros::context::Clock;
use taverne::prompt::tokens::TokenCounter;
use taverne::store::presets::chat_completion::{ORDER_CHARACTER, Preset};
use taverne::store::settings::personas::Position;

/// A model taverne has a tokenizer for, so a logit bias text has token ids.
pub(crate) const MODEL: &str = "openai/gpt-4o";

/// A chat the character spoke last in: the greeting, the persona's question
/// and the character's answer.
pub(crate) const CHAT: &str = concat!(
    "{}\n",
    r#"{"name":"Zoe","is_user":false,"mes":"The water is rising."}"#,
    "\n",
    r#"{"name":"Ada","is_user":true,"mes":"How fast?"}"#,
    "\n",
    r#"{"name":"Zoe","is_user":false,"mes":"Fast."}"#,
);

/// A preset with a main prompt, the card's description, its examples and the
/// chat history, and `extra` merged over its own keys.
pub(crate) fn preset(extra: &Value) -> Preset {
    let mut fields: Map<String, Value> = json!({
        "openai_max_context": 4095,
        "openai_max_tokens": 300,
        "prompts": [
            { "identifier": "main", "name": "Main Prompt", "system_prompt": true, "role": "system", "content": "Write {{char}}'s next reply." },
            { "identifier": "charDescription", "name": "Char Description", "system_prompt": true, "marker": true },
            { "identifier": "scenario", "name": "Scenario", "system_prompt": true, "marker": true },
            { "identifier": "charPersonality", "name": "Char Personality", "system_prompt": true, "marker": true },
            { "identifier": "dialogueExamples", "name": "Chat Examples", "system_prompt": true, "marker": true },
            { "identifier": "chatHistory", "name": "Chat History", "system_prompt": true, "marker": true },
        ],
        "prompt_order": [{
            "character_id": ORDER_CHARACTER,
            "order": [
                { "identifier": "main", "enabled": true },
                { "identifier": "charDescription", "enabled": true },
                { "identifier": "charPersonality", "enabled": true },
                { "identifier": "scenario", "enabled": true },
                { "identifier": "dialogueExamples", "enabled": true },
                { "identifier": "chatHistory", "enabled": true },
            ],
        }],
    })
    .as_object()
    .expect("an object")
    .clone();
    for (key, value) in extra.as_object().expect("an object") {
        fields.insert(key.clone(), value.clone());
    }
    Preset::from_fields(&fields)
}

/// One build to look at.
pub(crate) struct Case {
    pub(crate) preset: Preset,
    pub(crate) settings: Settings,
    pub(crate) chat: Chat,
    pub(crate) kind: Kind<'static>,
    /// The group's members, or `None` for a chat with one character.
    pub(crate) group: Option<&'static str>,
    pub(crate) card: Card,
}

impl Case {
    /// The preset's settings over the plain preset, on the plain chat.
    pub(crate) fn of(extra: Value) -> Self {
        let preset = preset(&extra);
        Self {
            settings: Settings::from_preset(&preset),
            preset,
            chat: Chat::parse(CHAT),
            kind: Kind::Normal,
            group: None,
            card: Card {
                name: "Zoe".to_owned(),
                description: "Zoe surveys the district.".to_owned(),
                ..Card::default()
            },
        }
    }

    pub(crate) fn build(&self) -> Vec<Message> {
        let counter = TokenCounter::new();
        let inputs = Inputs {
            card: Some(&self.card),
            persona: None,
            chat: Some(&self.chat),
            chat_id: "Zoe - 2026-11-29",
            clock: Clock::default(),
            random_seed: 1,
            model: MODEL,
            input: "",
        };
        let mut context = inputs.context();
        context.user = "Ada".to_owned();
        if let Some(group) = self.group {
            group.clone_into(&mut context.group);
        }
        let members: Option<Vec<String>> = self
            .group
            .map(|group| group.split(", ").map(str::to_owned).collect());
        build(Request {
            preset: &self.preset,
            chat: &self.chat,
            persona_at: Position::Nowhere,
            world_info: None,
            injections: &Prompts::default(),
            settings: &self.settings,
            kind: self.kind,
            group: members.as_deref(),
            context: &context,
            variables: inputs.variables(None),
            counter: &counter,
        })
        .messages
    }
}

/// Each message as `role: text`, with its name in brackets when it has one.
pub(crate) fn shown(messages: &[Message]) -> Vec<String> {
    messages
        .iter()
        .map(|message| match &message.name {
            Some(name) => format!("{} [{name}]: {}", message.role.as_str(), message.text),
            None => format!("{}: {}", message.role.as_str(), message.text),
        })
        .collect()
}
