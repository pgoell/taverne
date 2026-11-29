//! The example dialogue, as SillyTavern's `parseMesExamples` and
//! `formatInstructModeExamples` write it
//! (<https://github.com/SillyTavern/SillyTavern/blob/release/public/script.js>,
//! <https://github.com/SillyTavern/SillyTavern/blob/release/public/scripts/instruct-mode.js>).

use crate::prompt::macros::context::Context;
use crate::prompt::macros::context::variables::Variables;
use crate::prompt::macros::engine::evaluate;
use crate::prompt::template::instruct::{Instruct, Names, replace_name};

const START: &str = "<START>";

/// `examples` split into its `<START>` blocks, each opened by `heading` and
/// ended by a newline. Text before the first `<START>` is a block of its own.
pub(crate) fn blocks(examples: &str, heading: &str) -> Vec<String> {
    if examples.is_empty() || examples == START {
        return Vec::new();
    }
    let examples = if starts_with_start(examples) {
        examples.to_owned()
    } else {
        format!("{START}\n{}", examples.trim())
    };
    split_start(&examples)
        .into_iter()
        .skip(1)
        .map(|block| format!("{heading}{}\n", block.trim()))
        .collect()
}

/// The blocks wrapped in the instruct template's input and output sequences,
/// one message per speaker turn, each block under `heading`.
pub(crate) fn wrapped(
    blocks: &[String],
    instruct: &Instruct,
    heading: &str,
    context: &Context,
    variables: &mut Variables,
) -> Vec<String> {
    let headed = || -> Vec<String> {
        blocks
            .iter()
            .map(|block| replace_first_start_line(block, heading))
            .collect()
    };
    if instruct.skip_examples {
        return headed();
    }
    let user = Speaker::new(instruct, &context.user, true, context, variables);
    let char = Speaker::new(instruct, &context.char, false, context, variables);
    let separator = if instruct.wrap { "\n" } else { "" };
    let mut found = Vec::new();
    for block in blocks {
        let cleaned = replace_start(block).replace('\r', "");
        let turns = turns(&cleaned, &context.user, &context.char);
        if turns.is_empty() {
            continue;
        }
        if !heading.is_empty() {
            found.push(heading.to_owned());
        }
        for (is_user, text) in turns {
            let speaker = if is_user { &user } else { &char };
            let named = instruct.names_behavior == Names::Always
                || (instruct.names_behavior == Names::Force && is_user);
            let body = if named {
                format!("{}: {text}{}", speaker.name, speaker.suffix)
            } else {
                format!("{text}{}", speaker.suffix)
            };
            let parts = [speaker.prefix.as_str(), body.as_str()];
            let joined = parts
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(separator);
            found.push(joined);
        }
    }
    if found.is_empty() { headed() } else { found }
}

struct Speaker {
    name: String,
    prefix: String,
    suffix: String,
}

impl Speaker {
    fn new(
        instruct: &Instruct,
        name: &str,
        is_user: bool,
        context: &Context,
        variables: &mut Variables,
    ) -> Self {
        let (prefix, suffix) = if is_user {
            (&instruct.input_sequence, &instruct.input_suffix)
        } else {
            (&instruct.output_sequence, &instruct.output_suffix)
        };
        let mut prefix = prefix.clone();
        let mut suffix = suffix.clone();
        if instruct.r#macro {
            prefix = replace_name(&evaluate(&prefix, context, variables), name);
            suffix = replace_name(&evaluate(&suffix, context, variables), name);
            if suffix.is_empty() && instruct.wrap {
                suffix = "\n".to_owned();
            }
        }
        Self {
            name: name.to_owned(),
            prefix,
            suffix,
        }
    }
}

/// `parseExampleIntoIndividual` for a chat with one character: the block's
/// lines after the first, cut into turns where a line opens with a speaker's
/// name, that name taken off the turn's text once.
fn turns(block: &str, user: &str, char: &str) -> Vec<(bool, String)> {
    let user_mark = format!("{user}:");
    let char_mark = format!("{char}:");
    let mut found = Vec::new();
    let mut lines: Vec<&str> = Vec::new();
    let mut speaking: Option<bool> = None;
    let close = |lines: &mut Vec<&str>, is_user: bool, found: &mut Vec<(bool, String)>| {
        let mark = if is_user { &user_mark } else { &char_mark };
        let text = lines.join("\n").replacen(mark.as_str(), "", 1);
        found.push((is_user, text.trim().to_owned()));
        lines.clear();
    };
    for line in block.split('\n').skip(1) {
        if line.starts_with(&user_mark) {
            if speaking == Some(false) {
                close(&mut lines, false, &mut found);
            }
            speaking = Some(true);
        } else if line.starts_with(&char_mark) {
            if speaking == Some(true) {
                close(&mut lines, true, &mut found);
            }
            speaking = Some(false);
        }
        lines.push(line);
    }
    if let Some(is_user) = speaking {
        close(&mut lines, is_user, &mut found);
    }
    found
}

fn starts_with_start(text: &str) -> bool {
    text.starts_with(START)
}

/// `split(/<START>/gi)`.
fn split_start(text: &str) -> Vec<&str> {
    let lower = text.to_ascii_lowercase();
    let mark = START.to_ascii_lowercase();
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = lower[from..].find(&mark) {
        found.push(&text[from..from + at]);
        from += at + mark.len();
    }
    found.push(&text[from..]);
    found
}

/// `replace(/<START>/i, '{Example Dialogue:}')`.
fn replace_start(text: &str) -> String {
    replace_first_ignoring_case(text, START, "{Example Dialogue:}")
}

/// `replace(/<START>\n/i, heading)`.
fn replace_first_start_line(text: &str, heading: &str) -> String {
    replace_first_ignoring_case(text, "<START>\n", heading)
}

fn replace_first_ignoring_case(text: &str, needle: &str, with: &str) -> String {
    let lower = text.to_ascii_lowercase();
    match lower.find(&needle.to_ascii_lowercase()) {
        Some(at) => format!("{}{with}{}", &text[..at], &text[at + needle.len()..]),
        None => text.to_owned(),
    }
}
