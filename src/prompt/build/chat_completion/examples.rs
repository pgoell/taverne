//! The card's dialogue examples, split into the messages a chat completion
//! request carries them as.
//!
//! Follows `parseMesExamples` of SillyTavern's `public/script.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/script.js>)
//! and `setOpenAIMessageExamples` and `parseExampleIntoIndividual` of
//! `public/scripts/openai.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/openai.js>).

use super::message::{Message, Role, Source};
use crate::prompt::tokens::TokenCounter;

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

/// Who the examples are written by and counted for.
pub(super) struct Writers<'a> {
    /// The persona's name the card writes the examples with.
    pub(super) user: &'a str,
    /// The character's name the card writes the examples with.
    pub(super) char: &'a str,
    /// The members' names in a group chat: a line may open with any of them,
    /// and each message carries its speaker's name in front.
    pub(super) group: Option<&'a [String]>,
    pub(super) counter: &'a TokenCounter,
    pub(super) model: &'a str,
}

/// The card's `mes_example` as blocks of system messages, one block per
/// `<START>`. A line's speaker is told by the name it opens with.
pub(super) fn blocks(examples: &str, writers: &Writers<'_>) -> Vec<Vec<Message>> {
    split(examples)
        .iter()
        .enumerate()
        .map(|(block, text)| {
            let headed = text.replacen(START, HEADING, 1);
            individual(
                &headed.replace('\r', ""),
                writers.user,
                writers.char,
                writers.group,
            )
            .into_iter()
            .enumerate()
            .map(|(index, line)| {
                Message::named(
                    Role::System,
                    line.text,
                    line.name,
                    Source::Example {
                        block,
                        message: index,
                    },
                    writers.counter,
                    writers.model,
                )
            })
            .collect()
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
