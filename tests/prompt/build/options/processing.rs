//! The post-processing modes against what SillyTavern 1.19.0's own
//! `postProcessPrompt` makes of the same messages, which
//! `chat_completion/golden/processing.mjs` records into `chat_completion/golden/processing.json`.

use std::path::Path;

use serde_json::{Value, json};
use taverne::prompt::build::chat_completion::request::processing::{PromptNames, process};
use taverne::prompt::build::chat_completion::settings::Processing;
use taverne::provider::backend::{Message, Role};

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
        ..Message::new(role, raw["content"].as_str().unwrap_or_default())
    }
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
        let processed = process(messages, mode(name), &names);
        assert_eq!(
            serde_json::to_value(&processed).expect("messages serialise"),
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
