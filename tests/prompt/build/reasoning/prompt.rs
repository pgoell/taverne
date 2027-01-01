use serde_json::{Map, Value, json};
use taverne::format::card::Card;
use taverne::format::chat::Chat;
use taverne::prompt::build::chat_completion::settings::Settings as Shape;
use taverne::prompt::build::chat_completion::{Request, build};
use taverne::prompt::build::context::Inputs;
use taverne::prompt::build::context::Kind;
use taverne::prompt::build::reasoning::history::{Turn, add};
use taverne::prompt::build::reasoning::stored::Reasoning;
use taverne::prompt::build::reasoning::template::Settings as Thinking;
use taverne::prompt::injection::prompts::Prompts;
use taverne::prompt::macros::context::variables::Variables;
use taverne::prompt::macros::context::{Clock, Context};
use taverne::prompt::regex::scripts::Scripts;
use taverne::prompt::tokens::TokenCounter;
use taverne::store::presets::chat_completion::{ORDER_CHARACTER, Preset};
use taverne::store::settings::personas::Position;

use crate::text_completion::Fixture;

const CHAT: &str = concat!(
    r#"{"chat_metadata":{}}"#,
    "\n",
    r#"{"name":"Zoe","is_user":false,"mes":"First.","extra":{"reasoning":"old thought"}}"#,
    "\n",
    r#"{"name":"Ada","is_user":true,"mes":"Go on."}"#,
    "\n",
    r#"{"name":"Zoe","is_user":false,"mes":"Second.","extra":{"reasoning":"new thought"}}"#,
    "\n",
    r#"{"name":"Ada","is_user":true,"mes":"And?"}"#,
);

fn thinking(max_additions: usize) -> Thinking {
    Thinking {
        add_to_prompts: true,
        max_additions,
        ..Thinking::default()
    }
}

fn context(chat: &Chat) -> Context {
    let card = Card {
        name: "Zoe".to_owned(),
        ..Card::default()
    };
    Inputs {
        card: Some(&card),
        persona: None,
        chat: Some(chat),
        chat_id: "Zoe",
        clock: Clock::default(),
        random_seed: 1,
        model: "openai/gpt-4o",
        input: "",
    }
    .context()
}

fn reasoned(chat: &Chat, settings: &Thinking, continuing: bool) -> Chat {
    cached(chat, settings, continuing, None)
}

/// The same, for a prompt whose provider caches from `cache_depth` up.
fn cached(chat: &Chat, settings: &Thinking, continuing: bool, cache_depth: Option<usize>) -> Chat {
    let context = context(chat);
    let turn = Turn {
        settings,
        scripts: &Scripts::default(),
        context: &context,
        continuing,
        cache_depth,
    };
    add(chat, &turn, &mut Variables::default()).into_owned()
}

fn preset() -> Preset {
    let fields: Map<String, Value> = json!({
        "openai_max_context": 4095,
        "openai_max_tokens": 10,
        "prompts": [
            { "identifier": "chatHistory", "name": "Chat History", "system_prompt": true, "marker": true },
        ],
        "prompt_order": [{
            "character_id": ORDER_CHARACTER,
            "order": [{ "identifier": "chatHistory", "enabled": true }],
        }],
    })
    .as_object()
    .expect("an object")
    .clone();
    Preset::from_fields(&fields)
}

/// The chat completion messages built from `chat`.
fn chat_completion(chat: &Chat) -> Vec<String> {
    let preset = preset();
    let built = build(Request {
        preset: &preset,
        chat,
        persona_at: Position::Nowhere,
        world_info: None,
        injections: &Prompts::default(),
        settings: &Shape::default(),
        context: &context(chat),
        variables: Variables::default(),
        counter: &TokenCounter::new(),
        kind: Kind::Normal,
        group: None,
    });
    built
        .messages
        .into_iter()
        .map(|message| message.text)
        .collect()
}

#[test]
fn a_chat_completion_prompt_carries_the_newest_reasoning_up_to_the_limit() {
    let chat = Chat::parse(CHAT);
    assert_eq!(
        chat_completion(&reasoned(&chat, &thinking(1), false)),
        [
            "[Start a new Chat]",
            "First.",
            "Go on.",
            "<think>\nnew thought\n</think>\n\nSecond.",
            "And?",
        ]
    );
    assert_eq!(
        chat_completion(&reasoned(&chat, &thinking(2), false))[1],
        "<think>\nold thought\n</think>\n\nFirst."
    );
}

#[test]
fn reasoning_stays_out_while_the_setting_is_off() {
    let chat = Chat::parse(CHAT);
    let off = Thinking::default();
    assert_eq!(reasoned(&chat, &off, false).render(), chat.render());
}

#[test]
fn a_hidden_message_brings_no_reasoning_and_takes_no_place_in_the_limit() {
    let mut chat = Chat::parse(CHAT);
    assert!(chat.set_hidden(2, true));
    let messages = chat_completion(&reasoned(&chat, &thinking(1), false));
    assert_eq!(messages[1], "<think>\nold thought\n</think>\n\nFirst.");
}

#[test]
fn continuing_a_message_with_reasoning_and_no_text_leaves_the_reasoning_open() {
    let chat = Chat::parse(&format!(
        "{CHAT}\n{}",
        r#"{"name":"Zoe","is_user":false,"mes":"","extra":{"reasoning":"half"}}"#
    ));
    let off = Thinking::default();
    let messages = chat_completion(&reasoned(&chat, &off, true));
    assert_eq!(messages.last().map(String::as_str), Some("<think>\nhalf"));
    assert!(messages.contains(&"Second.".to_owned()));
}

#[test]
fn the_template_strings_resolve_their_macros() {
    let chat = Chat::parse(CHAT);
    let mut settings = thinking(1);
    settings.template.prefix = "[{{char}} thinks: ".to_owned();
    settings.template.suffix = "]".to_owned();
    settings.template.separator = " ".to_owned();
    assert_eq!(
        chat_completion(&reasoned(&chat, &settings, false))[3],
        "[Zoe thinks: new thought] Second."
    );
}

#[test]
fn a_text_completion_prompt_carries_the_newest_reasoning_up_to_the_limit() {
    let mut plain = Fixture::read("plain");
    for (index, thought) in [(2, "mop it later"), (4, "who writes")] {
        let reasoning = Reasoning {
            text: thought.to_owned(),
            ..Reasoning::default()
        };
        assert!(plain.chat.set_extra(index, reasoning.to_extra()));
    }
    let chat = plain.chat.clone();

    plain.chat = reasoned(&chat, &thinking(1), false);
    let one = plain.prompt(Kind::Normal).text;
    assert!(
        one.contains("<think>\nwho writes\n</think>\n\nA letter?"),
        "{one}"
    );
    assert!(!one.contains("mop it later"), "{one}");

    plain.chat = reasoned(&chat, &thinking(2), false);
    let two = plain.prompt(Kind::Normal).text;
    assert!(
        two.contains("<think>\nmop it later\n</think>\n\n*He steps aside.*"),
        "{two}"
    );
}

/// Which of `chat`'s messages were given reasoning.
fn given(chat: &Chat, cache_depth: Option<usize>) -> Vec<usize> {
    let with = cached(chat, &thinking(10), false, cache_depth);
    (0..chat.len())
        .filter(|&at| with.message(at).unwrap().text() != chat.message(at).unwrap().text())
        .collect()
}

#[test]
fn reasoning_stops_where_the_cached_history_begins() {
    let chat = Chat::parse(CHAT);

    assert_eq!(given(&chat, None), [0, 2]);
    assert_eq!(given(&chat, Some(4)), [0, 2]);
    assert_eq!(given(&chat, Some(3)), [2]);
    assert_eq!(given(&chat, Some(2)), [2]);
    assert_eq!(given(&chat, Some(1)), [0usize; 0]);
}

/// Messages without reasoning count towards the depth, and neighbours of one
/// role count once, as the breakpoint counts them.
#[test]
fn the_cached_depth_counts_runs_of_a_role_and_not_reasoning() {
    let line = |user: bool, reasoning: bool| {
        let mut line = json!({"name": "x", "is_user": user, "mes": "Words."});
        if reasoning {
            line["extra"] = json!({"reasoning": "thought"});
        }
        line.to_string()
    };
    let chat = Chat::parse(
        &[
            r#"{"chat_metadata":{}}"#.to_owned(),
            line(false, true),
            line(true, false),
            line(false, false),
            line(true, false),
            line(false, true),
            line(false, true),
            line(true, false),
        ]
        .join("\n"),
    );

    assert_eq!(given(&chat, Some(2)), [4, 5]);
    assert_eq!(given(&chat, Some(5)), [4, 5]);
    assert_eq!(given(&chat, Some(6)), [0, 4, 5]);
}

#[test]
fn a_continued_message_keeps_its_reasoning_whatever_is_cached() {
    let chat = Chat::parse(&CHAT[..CHAT.rfind('\n').unwrap()]);

    let with = cached(&chat, &thinking(10), true, Some(0));

    assert!(with.message(2).unwrap().text().contains("new thought"));
    assert_eq!(with.message(0).unwrap().text(), "First.");
}
