//! The card's dialogue examples, split into the messages a chat completion
//! request carries them as.
//!
//! Follows `parseMesExamples` of SillyTavern's `public/script.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/script.js>)
//! and `setOpenAIMessageExamples` and `parseExampleIntoIndividual` of
//! `public/scripts/openai.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/openai.js>).

use super::message::{Budget, Message, Role, Source};
use crate::prompt::macros::context::Context;
use crate::prompt::tokens::TokenCounter;
use crate::prompt::world_info::activation::Activated;

/// The marker a card puts between two blocks of examples.
const START: &str = "<START>";

/// What the first line of a block reads once `setOpenAIMessageExamples` has
/// replaced the marker. `parseExampleIntoIndividual` then skips that line.
const HEADING: &str = "{Example Dialogue:}";

/// The `name` a request carries for a message the persona speaks in an
/// example, SillyTavern's `system_name`.
pub const EXAMPLE_USER: &str = "example_user";

/// The same for a message the character speaks.
pub const EXAMPLE_ASSISTANT: &str = "example_assistant";

/// One message of an example block: the name the request carries and the text.
struct Line {
    name: &'static str,
    text: String,
}

/// The blocks of examples that fit the budget, each behind its own opening
/// line. A block the budget cannot hold whole is left out, and so is every
/// block after it.
pub(super) fn fitting(
    fields: &Context,
    world_info: Option<&Activated>,
    group: Option<&[String]>,
    opening: &Message,
    budget: &mut Budget,
    counter: &TokenCounter,
    model: &str,
) -> Vec<Message> {
    let mut all = blocks(&fields.mes_examples, &fields.user, &fields.char, group);
    if let Some(found) = world_info {
        for entry in &found.em_top {
            let parsed = blocks(&entry.content, &fields.user, &fields.char, group);
            all.splice(0..0, parsed);
        }
        for entry in &found.em_bottom {
            let parsed = blocks(&entry.content, &fields.user, &fields.char, group);
            all.extend(parsed);
        }
    }
    let mut kept = Vec::new();
    for (block, lines) in all.iter().enumerate() {
        let messages: Vec<Message> = lines
            .iter()
            .enumerate()
            .map(|(message, line)| {
                Message::named(
                    Role::System,
                    line.text.clone(),
                    line.name,
                    Source::Example { block, message },
                    counter,
                    model,
                )
            })
            .collect();
        let wanted = opening.tokens + messages.iter().map(|message| message.tokens).sum::<usize>();
        if !budget.affords(wanted) {
            break;
        }
        for message in std::iter::once(opening.clone()).chain(messages) {
            budget.take(message.tokens);
            if !message.text.is_empty() {
                kept.push(message);
            }
        }
    }
    kept
}

/// The card's `mes_example` as blocks of messages, one block per `<START>`.
///
/// `user` and `char` are the two names the card writes the examples with,
/// which is how a line's speaker is told. In a group chat, `group` holds the
/// members' names: a line may open with any of them, and each message carries
/// its speaker's name in front.
fn blocks(examples: &str, user: &str, char: &str, group: Option<&[String]>) -> Vec<Vec<Line>> {
    split(examples)
        .iter()
        .map(|block| {
            let headed = block.replacen(START, HEADING, 1);
            individual(&headed.replace('\r', ""), user, char, group)
        })
        .collect()
}

/// `parseMesExamples` for a chat completion, where every block is headed by
/// the marker rather than by the context template's example separator.
fn split(examples: &str) -> Vec<String> {
    if examples.is_empty() || examples == START {
        return Vec::new();
    }
    let owned = if examples.starts_with(START) {
        examples.to_owned()
    } else {
        format!("{START}\n{}", examples.trim())
    };
    split_ignoring_case(&owned)
        .into_iter()
        .skip(1)
        .map(|block| format!("{START}\n{}\n", block.trim()))
        .collect()
}

/// `split(/<START>/gi)`: the marker matches in any case. ASCII lowercasing
/// keeps every byte offset, so the offsets found in the lowered copy cut the
/// original.
fn split_ignoring_case(text: &str) -> Vec<&str> {
    let lowered = text.to_ascii_lowercase();
    let marker = START.to_ascii_lowercase();
    let mut cuts = vec![0];
    for (at, _) in lowered.match_indices(&marker) {
        cuts.push(at);
        cuts.push(at + marker.len());
    }
    cuts.push(text.len());
    cuts.chunks(2).map(|pair| &text[pair[0]..pair[1]]).collect()
}

/// `parseExampleIntoIndividual`: a line that opens with a name switches
/// speaker, and every line until the next switch belongs to the message
/// before it. A line that opens with another member's name makes that member
/// the one the character's messages are named after from then on.
fn individual(block: &str, user: &str, char: &str, group: Option<&[String]>) -> Vec<Line> {
    let members: Vec<String> = group
        .unwrap_or_default()
        .iter()
        .map(|name| format!("{name}:"))
        .collect();
    let own = format!("{char}:");
    let named = group.is_some();
    let mut speaker = char.to_owned();
    let mut out = Vec::new();
    let mut lines: Vec<&str> = Vec::new();
    let mut in_user = false;
    let mut in_char = false;
    for line in block.split('\n').skip(1) {
        if line.starts_with(&format!("{user}:")) {
            in_user = true;
            if in_char {
                out.push(message(&mut lines, &speaker, EXAMPLE_ASSISTANT, named));
            }
            in_char = false;
        } else if line.starts_with(&own) || members.iter().any(|tag| line.starts_with(tag)) {
            if !line.starts_with(&own) {
                speaker = line.split(':').next().unwrap_or_default().to_owned();
            }
            in_char = true;
            if in_user {
                out.push(message(&mut lines, user, EXAMPLE_USER, named));
            }
            in_user = false;
        }
        lines.push(line);
    }
    if in_user {
        out.push(message(&mut lines, user, EXAMPLE_USER, named));
    } else if in_char {
        out.push(message(&mut lines, &speaker, EXAMPLE_ASSISTANT, named));
    }
    out
}

/// `add_msg`: the lines so far as one message, with the first `<name>:` in
/// them taken out wherever it stands, which is what JavaScript's
/// `String.replace` with a string pattern does. In a group chat the name goes
/// back in front.
fn message(lines: &mut Vec<&str>, speaker: &str, name: &'static str, named: bool) -> Line {
    let joined = lines.join("\n");
    lines.clear();
    let tag = format!("{speaker}:");
    let text = match joined.find(&tag) {
        Some(at) => format!("{}{}", &joined[..at], &joined[at + tag.len()..]),
        None => joined,
    };
    let text = text.trim();
    Line {
        name,
        text: if named {
            format!("{speaker}: {text}")
        } else {
            text.to_owned()
        },
    }
}
