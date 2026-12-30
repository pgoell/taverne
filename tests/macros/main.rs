use std::collections::BTreeMap;

use taverne::prompt::macros::context::variables::Variables;
use taverne::prompt::macros::context::{Clock, Context, Message, Rules};
use taverne::prompt::macros::engine::evaluate;
use taverne::prompt::template::instruct::Instruct;

mod engines;
mod grammar;
mod lookups;
mod spans;

/// 2023-11-14T22:13:20.123Z, a Tuesday evening with a tenth of a second on it.
/// Every recorded row of a time macro was read against this moment.
pub const NOW: i64 = 1_700_000_000_123;

/// The values the tables resolve against. Every field is filled, so a row that
/// comes out empty means the macro read nothing rather than that the fixture
/// forgot it. Its clock stands at [`NOW`] under UTC, where every recorded row
/// of a time macro was read. The instruct family has its own tables, in
/// `tests/instruct`.
pub fn fixture() -> Context {
    Context {
        rules: Rules::Current,
        instruct: Some(Instruct {
            input_sequence: "### Instruction:".to_owned(),
            output_sequence: "### Response:".to_owned(),
            ..Instruct::default()
        }),
        system_prompt: Some("Answer plainly.".to_owned()),
        chat_start: "***".to_owned(),
        example_separator: "---".to_owned(),
        user: "Ada".to_owned(),
        char: "Bob".to_owned(),
        group: "Bob, Cleo".to_owned(),
        group_not_muted: "Bob".to_owned(),
        not_char: "Ada, Cleo".to_owned(),
        description: "A tinkerer.".to_owned(),
        personality: "Dry.".to_owned(),
        scenario: "A workshop.".to_owned(),
        persona: "A visitor.".to_owned(),
        mes_examples: "<START>\nBob: Hi.".to_owned(),
        char_prompt: "Stay in character.".to_owned(),
        prefer_char_prompt: false,
        char_instruction: "No lists.".to_owned(),
        char_depth_prompt: "Keep it short.".to_owned(),
        creator_notes: "Made in a hurry.".to_owned(),
        first_message: "Hello there.".to_owned(),
        alternate_greetings: vec!["Oh, hi.".to_owned(), "You again.".to_owned()],
        char_version: "2.1".to_owned(),
        image_prefix: "workshop, tools".to_owned(),
        image_negative_prefix: "blurry".to_owned(),
        input: "half a sentence".to_owned(),
        model: "claude-opus-4".to_owned(),
        is_mobile: false,
        last_generation_type: "normal".to_owned(),
        extensions: vec!["memory".to_owned()],
        max_prompt: 3072,
        max_context: 4096,
        max_response: 1024,
        authors_note: "Write plainly.".to_owned(),
        char_authors_note: "Bob mumbles.".to_owned(),
        default_authors_note: "Nothing yet.".to_owned(),
        reasoning_prefix: "<think>".to_owned(),
        reasoning_suffix: "</think>".to_owned(),
        reasoning_separator: "\n---\n".to_owned(),
        summary: "They met in a workshop.".to_owned(),
        default_expression: "neutral".to_owned(),
        last_expression: "joy".to_owned(),
        available_expressions: vec!["joy".to_owned(), "anger".to_owned()],
        outlets: BTreeMap::from([("badges".to_owned(), "A tidy bench.".to_owned())]),
        original: Some("the old text".to_owned()),
        clock: Clock {
            now: NOW,
            offset: 0,
        },
        chat_id: "chat-1".to_owned(),
        pick_reroll_seed: 0,
        random_seed: 0,
        messages: vec![
            Message {
                text: "Hi".to_owned(),
                is_user: true,
                ..Message::default()
            },
            Message {
                text: "Hello".to_owned(),
                swipes: Some(vec!["Hello".to_owned(), "Hi there".to_owned()]),
                swipe_id: Some(1),
                ..Message::default()
            },
        ]
        .into(),
        first_included_message_id: Some(4),
        first_displayed_message_id: Some(0),
    }
}

/// [`fixture`] under the rules of the engine before SillyTavern 1.19.0's.
pub fn legacy() -> Context {
    Context {
        rules: Rules::Legacy,
        ..fixture()
    }
}

/// [`fixture`] with the same moment at +05:30, where it is already the next
/// morning, so a value that only looked right under UTC shows up.
pub fn at_offset() -> Context {
    Context {
        clock: Clock {
            now: NOW,
            offset: 330,
        },
        ..fixture()
    }
}

/// Runs a table of `(what the row shows, input, expected output)` against
/// [`fixture`] and reports every row that disagrees, not just the first.
pub fn check(rows: &[(&str, &str, &str)]) {
    check_with(&fixture(), rows);
}

/// [`check_with`] for a table of `(input, expected output)`, where the input
/// says what the row shows.
pub fn check_calls(context: &Context, rows: &[(&str, &str)]) {
    let labelled: Vec<(&str, &str, &str)> = rows
        .iter()
        .map(|&(input, want)| (input, input, want))
        .collect();
    check_with(context, &labelled);
}

/// [`check`] against a context of the caller's own.
pub fn check_with(context: &Context, rows: &[(&str, &str, &str)]) {
    let wrong: Vec<String> = rows
        .iter()
        .filter_map(|&(shows, input, want)| {
            let got = evaluate(input, context, &mut Variables::default());
            (got != want).then(|| format!("{shows}\n  {input:?}\n  want {want:?}\n  got  {got:?}"))
        })
        .collect();
    assert!(
        wrong.is_empty(),
        "{} of {} rows differ:\n{}",
        wrong.len(),
        rows.len(),
        wrong.join("\n")
    );
}
