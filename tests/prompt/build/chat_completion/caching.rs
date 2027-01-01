//! A chat sent turn after turn, as a provider's cache sees it: each request
//! has to start with the prefix the one before it marked.

use serde_json::{Map, Value, json};
use taverne::format::card::Card;
use taverne::format::chat::Chat;
use taverne::prompt::build::chat_completion::message::{Message, Role, Source};
use taverne::prompt::build::chat_completion::request::prefix::{Break, broken};
use taverne::prompt::build::chat_completion::settings::Settings;
use taverne::prompt::build::chat_completion::{Request, build};
use taverne::prompt::build::context::Inputs;
use taverne::prompt::build::context::Kind;
use taverne::prompt::injection::prompts::Prompts;
use taverne::prompt::macros::context::Clock;
use taverne::prompt::tokens::TokenCounter;
use taverne::provider::backend::{self, Caching};
use taverne::provider::chat::openrouter::cache::breakpoints;
use taverne::store::presets::chat_completion::{ORDER_CHARACTER, Preset};
use taverne::store::settings::personas::Position;

const TURNS: usize = 10;

const MODEL: &str = "anthropic/claude-sonnet-4.5";

/// Where the request marks the prompt: the end of the system prompt, and two
/// changes of role into the history.
const CACHING: Caching = Caching {
    at_depth: Some(2),
    system_prompt: true,
    lifetime: backend::Lifetime::FiveMinutes,
};

fn preset(main: &str) -> Preset {
    let fields: Map<String, Value> = json!({
        "openai_max_context": 700,
        "openai_max_tokens": 100,
        "prompts": [
            { "identifier": "main", "name": "Main Prompt", "system_prompt": true, "role": "system", "content": main },
            { "identifier": "dialogueExamples", "name": "Chat Examples", "system_prompt": true, "marker": true },
            { "identifier": "chatHistory", "name": "Chat History", "system_prompt": true, "marker": true },
            { "identifier": "jailbreak", "name": "Post-History Instructions", "system_prompt": true, "role": "system", "content": "Stay in character. It is {{time}}." },
        ],
        "prompt_order": [{
            "character_id": ORDER_CHARACTER,
            "order": [
                { "identifier": "main", "enabled": true },
                { "identifier": "dialogueExamples", "enabled": true },
                { "identifier": "chatHistory", "enabled": true },
                { "identifier": "jailbreak", "enabled": true },
            ],
        }],
    })
    .as_object()
    .expect("an object")
    .clone();
    Preset::from_fields(&fields)
}

/// A chat of `turns` exchanges that ends on the user's message, as it stands
/// when the user has just sent one.
fn chat(turns: usize) -> Chat {
    let mut lines = vec!["{}".to_owned()];
    for turn in 0..turns {
        lines.push(
            json!({"name": "Ada", "is_user": true, "mes": format!("Tell me about the harbour, part {turn:02}.")})
                .to_string(),
        );
        lines.push(
            json!({"name": "Zoe", "is_user": false, "mes": format!("The harbour is busy today, part {turn:02}.")})
                .to_string(),
        );
    }
    lines.push(json!({"name": "Ada", "is_user": true, "mes": "And then?"}).to_string());
    Chat::parse(&lines.join("\n"))
}

/// The prompt of the `turn`th request, each on a clock and a seed of its own,
/// as the real turns are.
fn turn(preset: &Preset, settings: &Settings, turn: usize) -> Vec<Message> {
    let card = Card {
        name: "Zoe".to_owned(),
        mes_example:
            "<START>\n{{user}}: Hi.\n{{char}}: Hello.\n<START>\n{{user}}: Ships?\n{{char}}: Many."
                .to_owned(),
        ..Card::default()
    };
    let chat = chat(25 + turn);
    let counter = TokenCounter::new();
    let step = i64::try_from(turn).expect("a small turn");
    let inputs = Inputs {
        card: Some(&card),
        persona: None,
        chat: Some(&chat),
        chat_id: "Zoe - 2026-11-29",
        clock: Clock {
            now: 1_764_400_000_000 + step * 60_000,
            offset: 60,
        },
        random_seed: 1000 + u64::try_from(turn).expect("a small turn"),
        model: MODEL,
        input: "",
    };
    build(Request {
        preset,
        chat: &chat,
        persona_at: Position::Nowhere,
        world_info: None,
        injections: &Prompts::default(),
        settings,
        kind: Kind::Normal,
        group: None,
        context: &inputs.context(),
        variables: inputs.variables(None),
        counter: &counter,
    })
    .messages
}

fn sent(messages: &[Message]) -> Vec<backend::Message> {
    messages
        .iter()
        .map(|message| {
            let role = match message.role {
                Role::System => backend::Role::System,
                Role::User => backend::Role::User,
                Role::Assistant => backend::Role::Assistant,
                Role::Tool => backend::Role::Tool,
            };
            backend::Message::text(role, message.text.clone())
        })
        .collect()
}

fn first_kept(messages: &[Message]) -> Option<usize> {
    messages.iter().find_map(|message| match message.source {
        Source::ChatMessage(index) => Some(index),
        _ => None,
    })
}

/// Ten turns of a chat too long for the budget, on a step wide enough that the
/// start of the history does not move in them, and with the clock read after
/// the history: every request starts with the one before it up to that one's
/// breakpoint in the history, and its own
/// deeper breakpoint lands on the same message, so it reads the prefix the
/// turn before wrote.
#[test]
fn ten_turns_in_a_row_each_start_with_the_prefix_the_turn_before_marked() {
    let preset = preset("You are {{char}}, talking with {{user}}.");
    let settings = Settings {
        history_step: 20,
        ..Settings::default()
    };
    let prompts: Vec<Vec<Message>> = (0..TURNS)
        .map(|index| turn(&preset, &settings, index))
        .collect();
    assert!(
        first_kept(&prompts[0]).is_some_and(|index| index > 0),
        "this chat is meant to be cut"
    );

    for pair in prompts.windows(2) {
        let (before, now) = (&pair[0], &pair[1]);
        let marked = breakpoints(&sent(before), &CACHING);
        let shallow = *marked.last().expect("a breakpoint");
        assert_eq!(
            now[..=shallow],
            before[..=shallow],
            "the prefix moved: {:?}",
            broken(before, now)
        );
        assert!(
            breakpoints(&sent(now), &CACHING).contains(&shallow),
            "no breakpoint where the turn before wrote its prefix"
        );
        let system = now
            .iter()
            .take_while(|message| message.role == Role::System)
            .count();
        assert_eq!(
            breakpoints(&sent(now), &CACHING).first(),
            Some(&(system - 1)),
            "the system prompts the request opens with are cached apart"
        );
    }
}

/// SillyTavern's own cut keeps every message that fits, so the start of the
/// history moves on every turn, and the report names it.
#[test]
fn a_history_cut_on_every_turn_is_reported_as_the_break() {
    let preset = preset("You are {{char}}.");
    let settings = Settings {
        history_step: 1,
        ..Settings::default()
    };
    let before = turn(&preset, &settings, 0);
    let now = turn(&preset, &settings, 1);
    let first = first_kept(&before).expect("a history");

    let found = broken(&before, &now).expect("a break");
    assert_eq!(found.was, Source::ChatMessage(first));
    assert_eq!(found.now, Some(Source::ChatMessage(first + 2)));
}

#[test]
fn stepped_history_breaks_only_when_the_first_kept_message_advances() {
    let preset = preset("You are {{char}}.");
    for step in [2, 4, 10] {
        let settings = Settings {
            history_step: step,
            ..Settings::default()
        };
        let mut previous = turn(&preset, &settings, 0);
        let mut cuts = 0;
        for index in 1..=20 {
            let current = turn(&preset, &settings, index);
            let first = first_kept(&previous).unwrap();
            let next = first_kept(&current).unwrap();
            assert_eq!(next % step, 0);
            let end = *breakpoints(&sent(&previous), &CACHING).last().unwrap();
            if first == next {
                assert_eq!(previous[..=end], current[..=end]);
            } else {
                cuts += 1;
                assert_eq!(next, first + step);
                let found = broken(&previous, &current).unwrap();
                assert!(found.at <= end);
                assert_eq!(found.was, Source::ChatMessage(first));
                assert_eq!(found.now, Some(Source::ChatMessage(next)));
            }
            previous = current;
        }
        assert_eq!(cuts, 40 / step);
    }
}

#[test]
fn volatile_main_prompts_break_at_the_first_message_unless_pinned() {
    for main in [
        "It is {{time}}.",
        "Mood: {{random::calm::stormy::foggy::bright}}.",
    ] {
        let preset = preset(main);
        let live = Settings::default();
        let pinned = Settings {
            stabilize_prefix: true,
            prefix_seed: Some((
                Clock {
                    now: 1_764_400_000_000,
                    offset: 60,
                },
                1000,
            )),
            ..Settings::default()
        };
        let mut previous = turn(&preset, &live, 0);
        let first = previous[0].clone();
        let mut changed = false;
        for index in 1..=16 {
            let current = turn(&preset, &live, index);
            if previous[0] != current[0] {
                changed = true;
                assert_eq!(
                    broken(&previous, &current),
                    Some(Break {
                        at: 0,
                        was: Source::Prompt("main".to_owned()),
                        now: Some(Source::Prompt("main".to_owned())),
                    })
                );
            }
            let stable = turn(&preset, &pinned, index);
            assert_eq!(stable[0], first);
            assert_eq!(stable.last(), current.last());
            previous = current;
        }
        assert!(changed, "{main}");
    }
}

#[test]
fn broken_detects_changed_tool_calls_with_empty_text() {
    let counter = TokenCounter::new();
    let mut before = Message::new(
        Role::Assistant,
        String::new(),
        Source::ToolCalls(1),
        &counter,
        MODEL,
    );
    before
        .calls
        .push(taverne::prompt::build::tools::stored::Invocation {
            id: "call_1".to_owned(),
            display_name: "roll".to_owned(),
            name: "roll".to_owned(),
            parameters: r#"{"sides":6}"#.to_owned(),
            result: "4".to_owned(),
        });
    let mut now = before.clone();
    now.calls[0].parameters = r#"{"sides":20}"#.to_owned();

    assert_eq!(
        broken(&[before], &[now]),
        Some(Break {
            at: 0,
            was: Source::ToolCalls(1),
            now: Some(Source::ToolCalls(1)),
        })
    );
}
