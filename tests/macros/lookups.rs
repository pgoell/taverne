use taverne::prompt::macros::context::variables::Variables;
use taverne::prompt::macros::context::{Context, Message};
use taverne::prompt::macros::engine::evaluate;

use crate::{check, check_with, fixture};

/// Every macro in scope for issue #18, with the output SillyTavern 1.19.0's own
/// engine gives for the same input and the same values. The expected strings
/// were read off that engine, run over
/// `public/scripts/macros/{engine,definitions}` with the globals its macro
/// definitions touch replaced by this table's fixture.
///
/// `{{mesExamples}}` is the one row that differs: SillyTavern formats the card's
/// examples for instruct mode there, which needs settings the prompt builder
/// holds, so taverne makes it another name for `{{mesExamplesRaw}}`.
const LOOKUPS: &[(&str, &str, &str)] = &[
    ("{{user}}", "{{user}}", "Ada"),
    ("{{char}}", "{{char}}", "Bob"),
    ("{{group}}", "{{group}}", "Bob, Cleo"),
    ("{{charIfNotGroup}}", "{{charIfNotGroup}}", "Bob, Cleo"),
    ("{{description}}", "{{description}}", "A tinkerer."),
    ("{{charDescription}}", "{{charDescription}}", "A tinkerer."),
    ("{{personality}}", "{{personality}}", "Dry."),
    ("{{charPersonality}}", "{{charPersonality}}", "Dry."),
    ("{{scenario}}", "{{scenario}}", "A workshop."),
    ("{{charScenario}}", "{{charScenario}}", "A workshop."),
    ("{{persona}}", "{{persona}}", "A visitor."),
    ("{{mesExamples}}", "{{mesExamples}}", "<START>\nBob: Hi."),
    (
        "{{mesExamplesRaw}}",
        "{{mesExamplesRaw}}",
        "<START>\nBob: Hi.",
    ),
    ("{{charPrompt}}", "{{charPrompt}}", "Stay in character."),
    ("{{charInstruction}}", "{{charInstruction}}", "No lists."),
    ("{{charVersion}}", "{{charVersion}}", "2.1"),
    ("{{version}}", "{{version}}", "2.1"),
    ("{{char_version}}", "{{char_version}}", "2.1"),
    ("{{original}}", "{{original}}", "the old text"),
    (
        "{{original}} twice",
        "{{original}}/{{original}}",
        "the old text/",
    ),
    ("{{newline}}", "a{{newline}}b", "a\nb"),
    ("{{newline::3}}", "a{{newline::3}}b", "a\n\n\nb"),
    ("{{trim}}", "a\n\n{{trim}}\n\nb", "ab"),
    ("{{noop}}", "a{{noop}}b", "ab"),
    ("{{// ...}}", "a{{// a note}}b", "ab"),
    ("{{input}}", "{{input}}", "half a sentence"),
    ("{{model}}", "{{model}}", "claude-opus-4"),
    ("{{lastMessage}}", "{{lastMessage}}", "Hello"),
    ("{{lastMessageId}}", "{{lastMessageId}}", "1"),
    ("{{lastUserMessage}}", "{{lastUserMessage}}", "Hi"),
    ("{{lastCharMessage}}", "{{lastCharMessage}}", "Hello"),
    (
        "{{firstIncludedMessageId}}",
        "{{firstIncludedMessageId}}",
        "4",
    ),
    ("{{lastSwipeId}}", "{{lastSwipeId}}", "2"),
    ("{{currentSwipeId}}", "{{currentSwipeId}}", "2"),
    ("{{allChatRange}}", "{{allChatRange}}", "0-1"),
];

#[test]
fn every_macro_reads_its_value() {
    check(LOOKUPS);
}

/// SillyTavern's current engine registers only `{{charInstruction}}`; the
/// engine before it put the same field under `{{charJailbreak}}` too, which is
/// the name issue #18 asks for.
#[test]
fn char_jailbreak_is_another_name_for_char_instruction() {
    check(&[("{{charJailbreak}}", "{{charJailbreak}}", "No lists.")]);
}

#[test]
fn an_empty_chat_leaves_every_chat_macro_empty() {
    let context = Context {
        messages: Vec::new(),
        first_included_message_id: None,
        ..fixture()
    };
    check_with(
        &context,
        &[(
            "the chat macros on an empty chat",
            "[{{lastMessage}}{{lastMessageId}}{{allChatRange}}{{lastSwipeId}}{{currentSwipeId}}{{firstIncludedMessageId}}]",
            "[]",
        )],
    );
}

#[test]
fn a_value_the_context_does_not_hold_is_empty() {
    check_with(
        &Context::default(),
        &[(
            "the card fields with nothing filled in",
            "[{{description}}{{personality}}{{scenario}}{{persona}}{{charPrompt}}{{charInstruction}}{{charVersion}}{{mesExamples}}]",
            "[]",
        )],
    );
}

#[test]
fn an_unset_original_leaves_the_macro_in_the_text() {
    let context = Context {
        original: None,
        ..fixture()
    };
    check_with(
        &context,
        &[(
            "{{original}} with nothing to put there",
            "[{{original}}]",
            "[{{original}}]",
        )],
    );
}

#[test]
fn a_system_message_is_neither_the_last_user_nor_the_last_char_message() {
    let context = Context {
        messages: vec![
            Message {
                text: "Hi".to_owned(),
                is_user: true,
                ..Message::default()
            },
            Message {
                text: "Hello".to_owned(),
                ..Message::default()
            },
            Message {
                text: "a note".to_owned(),
                is_system: true,
                ..Message::default()
            },
        ],
        ..fixture()
    };
    check_with(
        &context,
        &[(
            "a system message closing the chat",
            "{{lastUserMessage}}/{{lastCharMessage}}/{{lastMessage}}",
            "Hi/Hello/a note",
        )],
    );
}

/// The swipe macros still count a message whose swipe is unwritten, which is
/// why they report a different message from `{{lastMessageId}}`.
#[test]
fn a_message_whose_swipe_is_unwritten_is_not_the_last_message() {
    let context = Context {
        messages: vec![
            Message {
                text: "Hello".to_owned(),
                ..Message::default()
            },
            Message {
                swipes: Some(vec!["one".to_owned()]),
                swipe_id: Some(1),
                ..Message::default()
            },
        ],
        ..fixture()
    };
    check_with(
        &context,
        &[(
            "a swipe that has been asked for but not written",
            "{{lastMessage}}/{{lastMessageId}}/{{lastSwipeId}}/{{currentSwipeId}}",
            "Hello/0/1/2",
        )],
    );
}

#[test]
fn group_holds_the_character_name_in_a_one_on_one_chat() {
    let context = Context {
        group: "Bob".to_owned(),
        ..fixture()
    };
    check_with(
        &context,
        &[(
            "a solo chat's group",
            "{{group}}/{{charIfNotGroup}}",
            "Bob/Bob",
        )],
    );
}

/// A second `{{original}}` in the same run is empty, but a fresh run starts
/// over, because the engine holds that flag rather than the context.
#[test]
fn the_first_original_of_a_run_consumes_it() {
    let context = fixture();
    assert_eq!(
        evaluate("{{original}}", &context, &mut Variables::default()),
        "the old text"
    );
    assert_eq!(
        evaluate("{{original}}", &context, &mut Variables::default()),
        "the old text"
    );
}

#[test]
fn the_context_template_markers_read_the_context() {
    let context = fixture();
    assert_eq!(
        evaluate("{{chatStart}}", &context, &mut Variables::default()),
        "***"
    );
    assert_eq!(
        evaluate("{{exampleSeparator}}", &context, &mut Variables::default()),
        "---"
    );
    assert_eq!(
        evaluate("{{chatSeparator}}", &context, &mut Variables::default()),
        "---"
    );
}
