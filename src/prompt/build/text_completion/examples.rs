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
/// one message per speaker turn, each block under `heading`. `group` holds
/// every member's name in a group chat, whose turns keep the name of whoever
/// spoke them.
pub(crate) fn wrapped(
    blocks: &[String],
    instruct: &Instruct,
    heading: &str,
    group: Option<&[String]>,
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
    let group_names =
        group.is_some() && matches!(instruct.names_behavior, Names::Always | Names::Force);
    let mut found = Vec::new();
    for block in blocks {
        let cleaned = replace_start(block).replace('\r', "");
        let turns = turns(&cleaned, &context.user, &context.char, group);
        if turns.is_empty() {
            continue;
        }
        if !heading.is_empty() {
            found.push(heading.to_owned());
        }
        for Spoken {
            is_user,
            name,
            text,
        } in turns
        {
            let speaker = if is_user { &user } else { &char };
            let named = !group_names
                && (instruct.names_behavior == Names::Always
                    || (instruct.names_behavior == Names::Force && is_user));
            let body = if group_names {
                format!("{name}: {text}{}", speaker.suffix)
            } else if named {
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

/// One turn of an example block: who spoke it and its text, the speaker's
/// name already taken off.
struct Spoken {
    is_user: bool,
    /// The persona's name for the persona's turn, and for a character's the
    /// name whose line last opened one, which in a group is the member's.
    name: String,
    text: String,
}

/// `parseExampleIntoIndividual`: the block's lines after the first, cut into
/// turns where a line opens with a speaker's name, that name taken off the
/// turn's text once.
///
/// In a group every member's name opens a character's turn, and the name that
/// comes off is the last one that did. SillyTavern never puts it back to the
/// speaker's, so a block whose later lines are the speaker's own still loses
/// the earlier member's name instead.
fn turns(block: &str, user: &str, char: &str, group: Option<&[String]>) -> Vec<Spoken> {
    let user_mark = format!("{user}:");
    let char_mark = format!("{char}:");
    let members: Vec<String> = group
        .unwrap_or_default()
        .iter()
        .map(|name| format!("{name}:"))
        .collect();
    let mut found = Vec::new();
    let mut lines: Vec<&str> = Vec::new();
    let mut speaking: Option<bool> = None;
    let mut bot = char.to_owned();
    let close = |lines: &mut Vec<&str>, is_user: bool, bot: &str, found: &mut Vec<Spoken>| {
        let name = if is_user { user } else { bot };
        let text = lines.join("\n").replacen(&format!("{name}:"), "", 1);
        found.push(Spoken {
            is_user,
            name: name.to_owned(),
            text: text.trim().to_owned(),
        });
        lines.clear();
    };
    for line in block.split('\n').skip(1) {
        if line.starts_with(&user_mark) {
            if speaking == Some(false) {
                close(&mut lines, false, &bot, &mut found);
            }
            speaking = Some(true);
        } else if line.starts_with(&char_mark) || members.iter().any(|mark| line.starts_with(mark))
        {
            if !line.starts_with(&char_mark) {
                let (name, _) = line.split_once(':').unwrap_or((line, ""));
                bot = name.to_owned();
            }
            if speaking == Some(true) {
                close(&mut lines, true, &bot, &mut found);
            }
            speaking = Some(false);
        }
        lines.push(line);
    }
    if let Some(is_user) = speaking {
        close(&mut lines, is_user, &bot, &mut found);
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
