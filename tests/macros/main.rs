use taverne::prompt::macros::context::variables::Variables;
use taverne::prompt::macros::context::{Clock, Context, Message};
use taverne::prompt::macros::engine::evaluate;
use taverne::prompt::template::instruct::Instruct;

mod chance;
mod clock;
mod grammar;
mod lookups;
mod spans;
mod variables;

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
        description: "A tinkerer.".to_owned(),
        personality: "Dry.".to_owned(),
        scenario: "A workshop.".to_owned(),
        persona: "A visitor.".to_owned(),
        mes_examples: "<START>\nBob: Hi.".to_owned(),
        char_prompt: "Stay in character.".to_owned(),
        char_instruction: "No lists.".to_owned(),
        char_version: "2.1".to_owned(),
        input: "half a sentence".to_owned(),
        model: "claude-opus-4".to_owned(),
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
        ],
        first_included_message_id: Some(4),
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
