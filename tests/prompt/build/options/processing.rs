//! The post-processing modes against what SillyTavern 1.19.0's own
//! `postProcessPrompt` makes of the same messages, which
//! `chat_completion/golden/processing.mjs` records into `chat_completion/golden/processing.json`.

use std::path::Path;

use serde_json::{Value, json};
use taverne::prompt::build::chat_completion::request::processing::{PromptNames, process};
use taverne::prompt::build::chat_completion::settings::Processing;
use taverne::provider::backend::{Detail, Medium, Message, Role};

fn recorded() -> Value {
    let at = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/prompt/build/chat_completion/golden/processing.json");
    let text = std::fs::read_to_string(&at).unwrap_or_else(|why| panic!("{}: {why}", at.display()));
    serde_json::from_str(&text).expect("the golden parses")
}

fn message(raw: &Value) -> Message {
    let role = match raw["role"].as_str() {
        Some("user") => Role::User,
        Some("assistant") => Role::Assistant,
        _ => Role::System,
    };
    Message {
        name: raw["name"].as_str().map(ToOwned::to_owned),
        ..Message::text(role, raw["content"].as_str().unwrap_or_default())
    }
}

/// A message as SillyTavern records it, `name` only where it has one.
fn recorded_shape(message: &Message) -> Value {
    let role = match message.role {
        Role::System => "system",
        Role::User => "user",
        Role::Assistant => "assistant",
        Role::Tool => "tool",
    };
    let mut shape = json!({"role": role, "content": message.content});
    if let Some(name) = &message.name {
        shape["name"] = json!(name);
    }
    shape
}

fn mode(name: &str) -> Processing {
    match name {
        "" => Processing::None,
        "merge" => Processing::Merge,
        "merge_tools" => Processing::MergeTools,
        "semi" => Processing::Semi,
        "semi_tools" => Processing::SemiTools,
        "strict" => Processing::Strict,
        "strict_tools" => Processing::StrictTools,
        "single" => Processing::Single,
        other => panic!("no mode {other}"),
    }
}

fn check(name: &str) {
    let recorded = recorded();
    let group: Vec<String> = recorded["names"]["group"]
        .as_array()
        .expect("group names")
        .iter()
        .map(|name| name.as_str().expect("a name").to_owned())
        .collect();
    let names = PromptNames {
        char: recorded["names"]["char"].as_str().expect("a name"),
        user: recorded["names"]["user"].as_str().expect("a name"),
        group: &group,
    };
    for case in recorded["cases"].as_array().expect("cases") {
        let label = case["label"].as_str().expect("a label");
        let messages: Vec<Message> = case["messages"]
            .as_array()
            .expect("messages")
            .iter()
            .map(message)
            .collect();
        let processed = process(messages, mode(name), &names).messages;
        assert_eq!(
            processed.iter().map(recorded_shape).collect::<Value>(),
            case["processed"][name],
            "{label}, mode {name:?}"
        );
    }
}

#[test]
fn none_leaves_the_messages_as_built() {
    check("");
}

#[test]
fn merge_joins_neighbours_of_one_role() {
    check("merge");
    check("merge_tools");
}

#[test]
fn semi_strict_keeps_one_system_message_at_the_start() {
    check("semi");
    check("semi_tools");
}

#[test]
fn strict_has_the_user_speak_first() {
    check("strict");
    check("strict_tools");
}

#[test]
fn single_user_sends_one_user_message() {
    check("single");
}

#[test]
fn the_recording_covers_every_mode() {
    let recorded = recorded();
    let modes: Vec<&str> = recorded["cases"][0]["processed"]
        .as_object()
        .expect("modes")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        json!(modes),
        json!([
            "",
            "merge",
            "merge_tools",
            "semi",
            "semi_tools",
            "strict",
            "strict_tools",
            "single"
        ])
    );
}

#[test]
fn merging_keeps_the_media_of_every_message_it_joins() {
    let picture = |url: &str| Medium::Image {
        url: url.to_owned(),
        detail: Detail::Auto,
    };
    let messages = vec![
        Message {
            media: vec![picture("data:image/png;base64,AA==")],
            ..Message::text(Role::User, "Look.")
        },
        Message {
            media: vec![picture("data:image/png;base64,AQ==")],
            ..Message::text(Role::User, "")
        },
    ];
    let names = PromptNames {
        char: "Seraphina",
        user: "User",
        group: &[],
    };
    let processed = process(messages, Processing::Merge, &names).messages;
    assert_eq!(
        processed,
        vec![Message {
            media: vec![
                picture("data:image/png;base64,AA=="),
                picture("data:image/png;base64,AQ==")
            ],
            ..Message::text(Role::User, "Look.\n\n")
        }]
    );
}

fn called() -> Vec<Message> {
    let call = taverne::provider::backend::ToolCall {
        id: "call_1".to_owned(),
        name: "roll_dice".to_owned(),
        arguments: "{}".to_owned(),
    };
    vec![
        Message::text(Role::User, "Roll."),
        Message {
            tool_calls: vec![call],
            ..Message::text(Role::Assistant, "")
        },
        Message {
            tool_call_id: Some("call_1".to_owned()),
            ..Message::text(Role::Tool, "d6: 4")
        },
        Message {
            tool_call_id: Some("call_1".to_owned()),
            ..Message::text(Role::Tool, "d6: 2")
        },
    ]
}

#[test]
fn a_tools_mode_keeps_the_calls_and_each_result_apart() {
    let names = PromptNames {
        char: "Bea",
        user: "Ann",
        group: &[],
    };
    let kept = process(called(), Processing::MergeTools, &names).messages;
    assert_eq!(kept, called());
}

#[test]
fn a_mode_without_tools_drops_the_calls_and_sends_the_results_as_the_users() {
    let names = PromptNames {
        char: "Bea",
        user: "Ann",
        group: &[],
    };
    let merged = process(called(), Processing::Merge, &names).messages;
    assert_eq!(
        merged,
        [
            Message::text(Role::User, "Roll."),
            Message::text(Role::Assistant, ""),
            Message::text(Role::User, "d6: 4\n\nd6: 2"),
        ]
    );
}
