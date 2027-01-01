//! The chat completion messages SillyTavern 1.19.0 itself records for
//! `golden/cases.json`, written by `golden/record.mjs`.
//!
//! The recorder holds that release's own `prepareOpenAIMessages` and the
//! functions it calls, so a golden that no longer matches says taverne reads
//! one of them differently. Only `substituteParams` and the tokenizer under
//! `tokenHandler` are stubbed there, and the cases name a model taverne has
//! no tokenizer for so that both sides count alike.

mod caching;
mod once;
mod variables;

use std::path::Path;

use serde_json::{Map, Value, json};
use taverne::format::card::Card;
use taverne::format::chat::Chat;
use taverne::prompt::build::chat_completion::message::{Message, Source};
use taverne::prompt::build::chat_completion::settings::Settings;
use taverne::prompt::build::chat_completion::{Request, build};
use taverne::prompt::build::context::Inputs;
use taverne::prompt::build::context::Kind;
use taverne::prompt::injection::prompts::{Place, Prompts};
use taverne::prompt::macros::context::Clock;
use taverne::prompt::tokens::TokenCounter;
use taverne::prompt::world_info::activation::{Activated, Active};
use taverne::store::presets::chat_completion::{ORDER_CHARACTER, Preset};
use taverne::store::settings::personas::{Persona, Position, Role};

/// The inputs every golden was recorded from.
fn cases() -> Value {
    let at = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/prompt/build/chat_completion/golden/cases.json");
    let text = std::fs::read_to_string(&at).unwrap_or_else(|why| panic!("{}: {why}", at.display()));
    serde_json::from_str(&text).expect("the cases parse")
}

/// A golden, as the recorder wrote it.
fn golden(label: &str) -> Value {
    let at = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/prompt/build/chat_completion/golden")
        .join(format!("{label}.json"));
    let text = std::fs::read_to_string(&at).unwrap_or_else(|why| panic!("{}: {why}", at.display()));
    serde_json::from_str(&text).expect("the golden parses")
}

fn one(cases: &Value, label: &str) -> Value {
    cases["cases"]
        .as_array()
        .expect("a list of cases")
        .iter()
        .find(|case| case["label"] == label)
        .unwrap_or_else(|| panic!("no case {label}"))
        .clone()
}

fn text(fields: &Value, key: &str) -> String {
    fields[key].as_str().unwrap_or_default().to_owned()
}

/// The two objects of one key merged, the case's own winning, which is how
/// the recorder reads a case that changes one setting or one card field.
fn merged(cases: &Value, case: &Value, key: &str) -> Value {
    let mut out = cases[key].as_object().cloned().unwrap_or_default();
    if let Some(own) = case[key].as_object() {
        for (name, value) in own {
            out.insert(name.clone(), value.clone());
        }
    }
    Value::Object(out)
}

fn card(fields: &Value, name: &str) -> Card {
    Card {
        name: name.to_owned(),
        description: text(fields, "description"),
        personality: text(fields, "personality"),
        scenario: text(fields, "scenario"),
        mes_example: text(fields, "mes_example"),
        system_prompt: text(fields, "system_prompt"),
        post_history_instructions: text(fields, "post_history_instructions"),
        ..Card::default()
    }
}

fn persona(cases: &Value) -> Persona {
    Persona {
        avatar: "ada.png".to_owned(),
        name: text(cases, "name1"),
        description: text(&cases["persona"], "description"),
        position: Position::of(cases["persona"]["position"].as_i64().expect("a position")),
        depth: 4,
        role: Role::System,
        lorebook: String::new(),
        title: String::new(),
    }
}

fn chat(case: &Value) -> Chat {
    let lines: Vec<String> = std::iter::once("{}".to_owned())
        .chain(
            case["chat"]
                .as_array()
                .expect("a chat")
                .iter()
                .map(ToString::to_string),
        )
        .collect();
    Chat::parse(&lines.join("\n"))
}

fn settings(fields: &Value) -> Settings {
    Settings {
        wi_format: text(fields, "wi_format"),
        scenario_format: text(fields, "scenario_format"),
        personality_format: text(fields, "personality_format"),
        new_chat_prompt: text(fields, "new_chat_prompt"),
        new_example_chat_prompt: text(fields, "new_example_chat_prompt"),
        send_if_empty: text(fields, "send_if_empty"),
        impersonation_prompt: text(fields, "impersonation_prompt"),
        prefer_character_prompt: fields["prefer_character_prompt"]
            .as_bool()
            .unwrap_or_default(),
        prefer_character_jailbreak: fields["prefer_character_jailbreak"]
            .as_bool()
            .unwrap_or_default(),
        collapse_newlines: fields["collapse_newlines"].as_bool().unwrap_or_default(),
        pin_examples: fields["pin_examples"].as_bool().unwrap_or_default(),
        history_step: 1,
        ..Settings::default()
    }
}

/// The preset the recorder was given: the shared prompts and order, with the
/// case's own appended, under the one character id the prompt manager reads.
fn preset(cases: &Value, case: &Value) -> Preset {
    let prompts: Vec<Value> = cases["preset"]["prompts"]
        .as_array()
        .expect("prompts")
        .iter()
        .chain(case["extra_prompts"].as_array().unwrap_or(&Vec::new()))
        .cloned()
        .collect();
    let order: Vec<Value> = cases["preset"]["order"]
        .as_array()
        .expect("an order")
        .iter()
        .chain(case["extra_order"].as_array().unwrap_or(&Vec::new()))
        .cloned()
        .collect();
    let settings = merged(cases, case, "settings");
    let fields: Map<String, Value> = [
        ("prompts".to_owned(), Value::Array(prompts)),
        (
            "prompt_order".to_owned(),
            json!([{ "character_id": ORDER_CHARACTER, "order": order }]),
        ),
        (
            "openai_max_context".to_owned(),
            settings["openai_max_context"].clone(),
        ),
        (
            "openai_max_tokens".to_owned(),
            settings["openai_max_tokens"].clone(),
        ),
    ]
    .into_iter()
    .collect();
    Preset::from_fields(&fields)
}

/// The extension prompts the case raises, read the way `setExtensionPrompt`
/// stores them.
fn injections(case: &Value) -> Prompts {
    let mut raised = Prompts::default();
    for (key, prompt) in case["extension_prompts"].as_object().unwrap_or(&Map::new()) {
        raised.set(
            key,
            prompt["value"].as_str().expect("a value"),
            Place::of(prompt["position"].as_i64().expect("a position")),
            prompt["depth"].as_i64().expect("a depth"),
            Role::of(prompt["role"].as_i64().expect("a role")),
        );
    }
    raised
}

fn world_info(case: &Value) -> Activated {
    let entries = |key: &str| -> Vec<Active> {
        case["world_info"][key]
            .as_array()
            .unwrap_or(&Vec::new())
            .iter()
            .enumerate()
            .map(|(uid, content)| Active {
                book: "lore".to_owned(),
                uid: i64::try_from(uid).expect("a small uid"),
                content: content.as_str().expect("an entry").to_owned(),
            })
            .collect()
    };
    Activated {
        before: entries("before"),
        after: entries("after"),
        ..Activated::default()
    }
}

/// Builds one case the way a caller would: the card, the persona and the chat
/// make the macro context, and the preset, the settings and the injections
/// make the request.
fn built(label: &str) -> Vec<Message> {
    let cases = cases();
    let case = one(&cases, label);
    let card = card(&merged(&cases, &case, "card"), &text(&cases, "name2"));
    let persona = persona(&cases);
    let chat = chat(&case);
    let settings = settings(&merged(&cases, &case, "settings"));
    let preset = preset(&cases, &case);
    let found = world_info(&case);
    let raised = injections(&case);
    let counter = TokenCounter::new();
    let context = Inputs {
        card: Some(&card),
        persona: Some(&persona),
        chat: Some(&chat),
        chat_id: "Zoe - 2026-11-29",
        clock: Clock::default(),
        random_seed: 1,
        model: cases["model"].as_str().expect("a model"),
        input: "",
    }
    .context();

    let built = build(Request {
        preset: &preset,
        chat: &chat,
        persona_at: persona.position,
        world_info: Some(&found),
        injections: &raised,
        settings: &settings,
        kind: match case["type"].as_str() {
            Some("impersonate") => Kind::Impersonate,
            Some("quiet") => Kind::Quiet(case["quiet_prompt"].as_str().expect("an instruction")),
            _ => Kind::Normal,
        },
        group: None,
        context: &context,
        variables: context_variables(),
        counter: &counter,
    });
    assert_eq!(
        built.exceeded,
        golden(label)["exceeded"].as_str().map(ToOwned::to_owned),
        "the budget ran out in one of the two and not the other"
    );
    built.messages
}

fn context_variables() -> taverne::prompt::macros::context::variables::Variables {
    taverne::prompt::macros::context::variables::Variables::default()
}

/// A message as the request carries it, which is what the recorder wrote.
fn sent(message: &Message) -> Value {
    let mut fields = json!({ "role": message.role.as_str(), "content": message.text });
    if let Some(name) = &message.name {
        fields["name"] = Value::String(name.clone());
    }
    fields
}

/// The golden with the identifiers dropped: SillyTavern keeps one per message
/// for its own prompt manager, and [`Source`] says more than it does.
fn recorded(label: &str) -> Vec<Value> {
    golden(label)["chat"]
        .as_array()
        .expect("a list of messages")
        .iter()
        .map(|message| {
            let mut fields = json!({ "role": message["role"], "content": message["content"] });
            if let Some(name) = message.get("name") {
                fields["name"] = name.clone();
            }
            fields
        })
        .collect()
}

fn check(label: &str) {
    let got: Vec<Value> = built(label).iter().map(sent).collect();
    assert_eq!(got, recorded(label));
}

/// A chat the budget holds whole: every prompt of the preset, the markers
/// filled, the examples and the whole history.
#[test]
fn a_plain_chat_matches_the_messages_recorded_from_sillytavern() {
    check("plain");
}

/// The persona's turn: the impersonation prompt goes after everything else.
#[test]
fn an_impersonation_matches_the_messages_recorded_from_sillytavern() {
    check("impersonate");
}

/// A quiet turn: its instruction is the last message of all.
#[test]
fn a_quiet_prompt_matches_the_messages_recorded_from_sillytavern() {
    check("quiet");
}

/// A chat the budget cannot hold: the oldest messages go and the examples with
/// them.
#[test]
fn a_long_chat_matches_the_messages_recorded_from_sillytavern() {
    check("cut");
}

/// A chat with world info above and below the character, an author's note and
/// a world info entry at one depth, the character's depth prompt deeper down,
/// and two preset prompts of their own injection orders.
#[test]
fn world_info_and_depth_injections_match_the_messages_recorded_from_sillytavern() {
    check("depth");
}

/// A chat summary and an author's note both below the main prompt, the
/// summary right under it and the note after the summary.
#[test]
fn a_summary_beside_the_main_prompt_matches_the_messages_recorded_from_sillytavern() {
    check("summary");
}

/// Examples pinned ahead of the history: they take the budget first, the
/// history loses all but its newest message, and `send_if_empty` follows a
/// chat the character spoke last in.
#[test]
fn pinned_examples_match_the_messages_recorded_from_sillytavern() {
    check("pinned");
    assert!(
        built("pinned")
            .iter()
            .any(|message| message.source == Source::EmptyUserMessage),
        "the message that stands in for an empty turn names itself"
    );
}

/// What each message came from, for the case that carries every kind of
/// source. Nothing in the goldens pins this, because SillyTavern's own
/// identifiers say less: every message of the history carries one of the
/// `chatHistory-<n>` it numbers them with, injected or not.
#[test]
fn every_message_names_what_it_came_from() {
    let labels: Vec<String> = built("depth").iter().map(label).collect();
    assert_eq!(
        labels,
        [
            "prompt main",
            "prompt worldInfoBefore",
            "prompt personaDescription",
            "prompt charDescription",
            "prompt charPersonality",
            "prompt scenario",
            "prompt worldInfoAfter",
            "new example chat",
            "example 0-0",
            "example 0-1",
            "new example chat",
            "example 1-0",
            "example 1-1",
            "new chat",
            "depth 9 deepNote",
            "chat 0",
            "chat 1",
            "depth 2 DEPTH_PROMPT",
            "chat 2",
            "depth 1 aside",
            "depth 1 2_floating_prompt+customDepthWI_1_0",
            "depth 1 loreGuard",
            "chat 3",
            "prompt jailbreak",
            "prompt style",
        ]
    );
}

/// The history is cut by whole messages from its oldest end, so what the model
/// reads is the newest run of the chat, each message as the chat holds it.
#[test]
fn the_history_is_cut_by_whole_messages_and_keeps_the_newest() {
    let cases = cases();
    let case = one(&cases, "cut");
    let sent = case["chat"]
        .as_array()
        .expect("a chat")
        .iter()
        .enumerate()
        .map(|(index, message)| (index, message["mes"].as_str().expect("a text").to_owned()))
        .collect::<Vec<_>>();
    let kept: Vec<(usize, String)> = built("cut")
        .iter()
        .filter_map(|message| match message.source {
            Source::ChatMessage(index) => Some((index, message.text.clone())),
            _ => None,
        })
        .collect();

    assert!(
        kept.len() < sent.len(),
        "this case is meant to run out of budget"
    );
    assert_eq!(kept, sent[sent.len() - kept.len()..]);
}

fn label(message: &Message) -> String {
    match &message.source {
        Source::Prompt(identifier) => format!("prompt {identifier}"),
        Source::NewChat => "new chat".to_owned(),
        Source::NewExampleChat => "new example chat".to_owned(),
        Source::Example { block, message } => format!("example {block}-{message}"),
        Source::ChatMessage(index) => format!("chat {index}"),
        Source::AtDepth { depth, parts } => format!("depth {depth} {}", parts.join("+")),
        Source::EmptyUserMessage => "empty user message".to_owned(),
        Source::ContinueNudge => "continue nudge".to_owned(),
        Source::ContinuePrefill(index) => format!("continued {index}"),
        Source::AssistantPrefill => "assistant prefill".to_owned(),
        Source::QuietPrompt => "quiet prompt".to_owned(),
        Source::ToolCalls(index) => format!("tool calls {index}"),
        Source::ToolResult(index) => format!("tool result {index}"),
    }
}
