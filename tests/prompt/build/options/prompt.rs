//! The options that change the built messages.

use serde_json::json;
use taverne::prompt::build::chat_completion::message::Source;
use taverne::prompt::build::chat_completion::settings::{
    Effort, Names, Processing, Settings, Verbosity,
};
use taverne::prompt::build::context::Kind;

use super::{Case, preset, shown};

#[test]
fn the_plain_preset_builds_the_plain_prompt() {
    assert_eq!(
        shown(&Case::of(json!({})).build()),
        [
            "system: Write Zoe's next reply.",
            "system: Zoe surveys the district.",
            "system: [Start a new Chat]",
            "assistant: The water is rising.",
            "user: How fast?",
            "assistant: Fast.",
        ]
    );
}

#[test]
fn reads_every_option_off_the_preset() {
    let settings = Settings::from_preset(&preset(&json!({
        "new_group_chat_prompt": "[Group: {{group}}]",
        "impersonation_prompt": "[As {{user}}]",
        "continue_nudge_prompt": "[Go on]",
        "group_nudge_prompt": "[Only {{char}}]",
        "names_behavior": 1,
        "squash_system_messages": true,
        "continue_prefill": true,
        "assistant_prefill": "Sure,",
        "assistant_impersonation": "Well,",
        "bias_preset_selected": "Anti-bond",
        "seed": 7,
        "show_thoughts": false,
        "reasoning_effort": "max",
        "verbosity": "low",
        "enable_web_search": true,
        "openrouter_middleout": "off",
        "custom_prompt_post_processing": "claude",
    })));
    assert_eq!(
        settings,
        Settings {
            new_group_chat_prompt: "[Group: {{group}}]".to_owned(),
            impersonation_prompt: "[As {{user}}]".to_owned(),
            continue_nudge_prompt: "[Go on]".to_owned(),
            group_nudge_prompt: "[Only {{char}}]".to_owned(),
            names: Names::Completion,
            squash_system_messages: true,
            continue_prefill: true,
            assistant_prefill: "Sure,".to_owned(),
            assistant_impersonation: "Well,".to_owned(),
            bias_preset_selected: "Anti-bond".to_owned(),
            seed: 7,
            show_thoughts: false,
            reasoning_effort: Effort::Max,
            verbosity: Verbosity::Low,
            enable_web_search: true,
            middle_out: Some(false),
            processing: Processing::Merge,
            ..Settings::default()
        }
    );
}

#[test]
fn a_group_chat_opens_with_the_group_line_and_ends_with_the_nudge() {
    let mut case = Case::of(json!({}));
    case.group = Some("Zoe, Bram");
    let messages = shown(&case.build());
    assert_eq!(
        messages[2],
        "system: [Start a new group chat. Group members: Zoe, Bram]"
    );
    assert_eq!(
        messages.last().map(String::as_str),
        Some("system: [Write the next reply only as Zoe.]")
    );
}

#[test]
fn the_group_nudge_takes_the_role_its_prompt_gives_it() {
    let mut case = Case::of(json!({
        "group_nudge_prompt": "[Only {{char}} now]",
    }));
    case.preset
        .prompts
        .push(taverne::store::presets::chat_completion::Prompt {
            identifier: "groupNudge".to_owned(),
            role: "user".to_owned(),
            ..Default::default()
        });
    case.preset.prompt_order[0]
        .order
        .push(taverne::store::presets::chat_completion::OrderEntry {
            identifier: "groupNudge".to_owned(),
            enabled: true,
        });
    case.group = Some("Zoe, Bram");
    assert_eq!(
        shown(&case.build()).last().map(String::as_str),
        Some("user: [Only Zoe now]")
    );
}

#[test]
fn impersonation_ends_with_its_prompt_and_drops_the_group_nudge() {
    let mut case = Case::of(json!({ "impersonation_prompt": "[Write as {{user}}.]" }));
    case.kind = Kind::Impersonate;
    case.group = Some("Zoe, Bram");
    let messages = shown(&case.build());
    assert_eq!(
        messages.last().map(String::as_str),
        Some("system: [Write as Ada.]")
    );
    assert!(!messages.iter().any(|message| message.contains("only as")));
}

#[test]
fn continuing_sends_the_message_last_with_the_nudge_after_it() {
    let mut case =
        Case::of(json!({ "continue_nudge_prompt": "[Go on from: {{lastChatMessage}}]" }));
    case.kind = Kind::Continue;
    let messages = shown(&case.build());
    assert_eq!(
        messages[2..],
        [
            "system: [Start a new Chat]",
            "assistant: The water is rising.",
            "user: How fast?",
            "assistant: Fast.",
            "system: [Go on from: Fast.]",
        ]
    );
}

#[test]
fn continue_prefill_sends_the_message_last_behind_the_assistant_prefill() {
    let mut case = Case::of(json!({
        "continue_prefill": true,
        "assistant_prefill": "{{char}} thinks.",
    }));
    case.kind = Kind::Continue;
    let built = case.build();
    assert_eq!(
        shown(&built)[3..],
        [
            "assistant: The water is rising.",
            "user: How fast?",
            "assistant: Zoe thinks.\n\nFast.",
        ]
    );
    assert_eq!(
        built.last().map(|message| &message.source),
        Some(&Source::ContinuePrefill(2))
    );
}

#[test]
fn the_assistant_prefill_is_the_last_message() {
    let case = Case::of(json!({ "assistant_prefill": "{{char}}:" }));
    assert_eq!(
        shown(&case.build()).last().map(String::as_str),
        Some("assistant: Zoe:")
    );
}

#[test]
fn impersonation_takes_its_own_prefill() {
    let mut case = Case::of(json!({
        "assistant_prefill": "Not this.",
        "assistant_impersonation": "{{user}}:",
    }));
    case.kind = Kind::Impersonate;
    assert_eq!(
        shown(&case.build()).last().map(String::as_str),
        Some("assistant: Ada:")
    );
}

#[test]
fn squashing_joins_neighbouring_system_messages_but_not_the_chat_line() {
    let case = Case::of(json!({ "squash_system_messages": true }));
    assert_eq!(
        shown(&case.build())[..3],
        [
            "system: Write Zoe's next reply.\nZoe surveys the district.",
            "system: [Start a new Chat]",
            "assistant: The water is rising.",
        ]
    );
}

#[test]
fn squashing_leaves_named_examples_apart() {
    let mut case = Case::of(json!({ "squash_system_messages": true }));
    case.card.mes_example = "<START>\n{{user}}: Hello?\n{{char}}: Hi.".to_owned();
    assert_eq!(
        shown(&case.build())[..5],
        [
            "system: Write Zoe's next reply.\nZoe surveys the district.",
            "system: [Example Chat]",
            "system [example_user]: Hello?",
            "system [example_assistant]: Hi.",
            "system: [Start a new Chat]",
        ]
    );
}

#[test]
fn the_formats_wrap_the_scenario_the_personality_and_the_examples_line() {
    let mut case = Case::of(json!({
        "scenario_format": "[Where: {{scenario}}]",
        "personality_format": "[Who: {{personality}}]",
        "new_example_chat_prompt": "[Examples for {{char}}]",
    }));
    case.card.scenario = "A flooded hall.".to_owned();
    case.card.personality = "Dry.".to_owned();
    case.card.mes_example = "<START>\n{{char}}: Hi.".to_owned();
    let messages = shown(&case.build());
    assert_eq!(
        messages[2..5],
        [
            "system: [Who: Dry.]",
            "system: [Where: A flooded hall.]",
            "system: [Examples for Zoe]",
        ]
    );
}

#[test]
fn names_in_content_open_every_message_with_its_speaker() {
    let case = Case::of(json!({ "names_behavior": 2 }));
    assert_eq!(
        shown(&case.build())[3..],
        [
            "assistant: Zoe: The water is rising.",
            "user: Ada: How fast?",
            "assistant: Zoe: Fast.",
        ]
    );
}

#[test]
fn names_in_completion_send_each_speaker_as_the_message_name() {
    let mut case = Case::of(json!({ "names_behavior": 1 }));
    case.chat = taverne::format::chat::Chat::parse(concat!(
        "{}\n",
        r#"{"name":"Zoe Ä.","is_user":false,"mes":"Hi."}"#,
    ));
    assert_eq!(
        shown(&case.build()).last().map(String::as_str),
        Some("assistant [Zoe___]: Hi.")
    );
}

#[test]
fn default_names_mark_a_group_chat_and_a_borrowed_voice_but_not_the_persona() {
    let mut case = Case::of(json!({}));
    case.group = Some("Zoe, Bram");
    assert_eq!(
        shown(&case.build())[3..6],
        [
            "assistant: Zoe: The water is rising.",
            "user: How fast?",
            "assistant: Zoe: Fast.",
        ]
    );

    let mut case = Case::of(json!({}));
    case.chat = taverne::format::chat::Chat::parse(concat!(
        "{}\n",
        r#"{"name":"Bram","is_user":false,"force_avatar":"bram.png","mes":"Rope!"}"#,
        "\n",
        r#"{"name":"Zoe","is_user":false,"mes":"Thanks."}"#,
    ));
    assert_eq!(
        shown(&case.build())[3..],
        ["assistant: Bram: Rope!", "assistant: Thanks."]
    );
}

#[test]
fn no_names_leaves_a_group_chat_unmarked() {
    let mut case = Case::of(json!({ "names_behavior": -1 }));
    case.group = Some("Zoe, Bram");
    assert_eq!(shown(&case.build())[3], "assistant: The water is rising.");
}
