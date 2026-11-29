//! `postProcessPrompt` and `mergeMessages` of SillyTavern's
//! `src/prompt-converters.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/prompt-converters.js>),
//! for messages that hold text and media. A merged message holds the texts of
//! the messages it is made of and then their media, where SillyTavern keeps
//! each medium in its place between the texts.
//!
//! The `_tools` modes keep tool calls and their results. The others drop the
//! calls and send each result as the user's.

use super::super::examples::{EXAMPLE_ASSISTANT, EXAMPLE_USER};
use super::super::settings::Processing;
use crate::provider::backend::{Message, Role};

/// `promptPlaceholder` of SillyTavern's `config.yaml` at its default: the user
/// message a strict prompt opens with when it has none, and the whole prompt
/// when merging leaves nothing.
const PLACEHOLDER: &str = "Let's get started.";

/// What joins two merged messages.
const JOIN: &str = "\n\n";

/// The names `mergeMessages` puts in front of a message whose speaker it
/// would otherwise lose, `getPromptNames`.
#[derive(Clone, Copy, Debug)]
pub struct PromptNames<'a> {
    /// The character's name, `char_name`.
    pub char: &'a str,
    /// The persona's name, `user_name`.
    pub user: &'a str,
    /// The group's members, `group_names`, which an example of the character
    /// may already open with.
    pub group: &'a [String],
}

impl PromptNames<'_> {
    fn starts_with_group_name(&self, text: &str) -> bool {
        self.group
            .iter()
            .any(|name| text.starts_with(&format!("{name}: ")))
    }
}

/// The messages as a mode leaves them, and where each came from.
#[derive(Clone, Debug, PartialEq)]
pub struct Processed {
    pub messages: Vec<Message>,
    /// For each message, the index of the newest message given to
    /// [`process`] that it holds. `None` for a placeholder the mode added.
    pub origins: Vec<Option<usize>>,
}

/// The messages as `mode` leaves them.
pub fn process(messages: Vec<Message>, mode: Processing, names: &PromptNames<'_>) -> Processed {
    let traced = messages
        .into_iter()
        .enumerate()
        .map(|(index, message)| (message, Some(index)))
        .collect();
    let options = match mode {
        Processing::None => None,
        Processing::Merge => Some(Merge::default()),
        Processing::MergeTools => Some(Merge {
            tools: true,
            ..Merge::default()
        }),
        Processing::Semi | Processing::SemiTools => Some(Merge {
            strict: true,
            tools: mode == Processing::SemiTools,
            ..Merge::default()
        }),
        Processing::Strict | Processing::StrictTools => Some(Merge {
            strict: true,
            placeholders: true,
            tools: mode == Processing::StrictTools,
            ..Merge::default()
        }),
        Processing::Single => Some(Merge {
            strict: true,
            single: true,
            ..Merge::default()
        }),
    };
    let traced = match options {
        Some(options) => merge(traced, names, options),
        None => traced,
    };
    let (messages, origins) = traced.into_iter().unzip();
    Processed { messages, origins }
}

/// The options of `mergeMessages`.
#[derive(Clone, Copy, Default)]
struct Merge {
    /// One system message, at the start.
    strict: bool,
    /// The user speaks first after it.
    placeholders: bool,
    /// Everything is the user's.
    single: bool,
    /// Tool calls and results stay as they are.
    tools: bool,
}

type Traced = Vec<(Message, Option<usize>)>;

fn placeholder() -> (Message, Option<usize>) {
    (Message::text(Role::User, PLACEHOLDER), None)
}

fn merge(mut messages: Traced, names: &PromptNames<'_>, options: Merge) -> Traced {
    for (message, _) in &mut messages {
        if !options.tools {
            untooled(message);
        }
        named(message, names, options.single);
    }
    let mut merged: Traced = Vec::new();
    for (message, origin) in messages {
        match merged.last_mut() {
            Some((last, last_origin))
                if last.role == message.role
                    && message.role != Role::Tool
                    && (!message.content.is_empty() || !message.media.is_empty()) =>
            {
                last.content.push_str(JOIN);
                last.content.push_str(&message.content);
                last.media.extend(message.media);
                *last_origin = origin.or(*last_origin);
            }
            _ => merged.push((message, origin)),
        }
    }
    if merged.is_empty() {
        merged.push(placeholder());
    }
    if !options.strict {
        return merged;
    }
    for (message, _) in merged.iter_mut().skip(1) {
        if message.role == Role::System {
            message.role = Role::User;
        }
    }
    if options.placeholders {
        let first = merged[0].0.role;
        if first == Role::System && merged.get(1).is_none_or(|next| next.0.role != Role::User) {
            merged.insert(1, placeholder());
        } else if first != Role::System && first != Role::User {
            merged.insert(0, placeholder());
        }
    }
    merge(
        merged,
        names,
        Merge {
            strict: false,
            single: false,
            ..options
        },
    )
}

/// A message without its tool calls, and a tool result as the user's.
fn untooled(message: &mut Message) {
    message.tool_calls.clear();
    message.tool_call_id = None;
    if message.role == Role::Tool {
        message.role = Role::User;
    }
}

/// The speaker's name in front of a message that loses its `name`, and the
/// role every message takes when the prompt is a single one.
fn named(message: &mut Message, names: &PromptNames<'_>, single: bool) {
    let name = message.name.take();
    let opens = |text: &str, speaker: &str| text.starts_with(&format!("{speaker}: "));
    let character = |message: &mut Message| {
        if !names.char.is_empty()
            && !opens(&message.content, names.char)
            && !names.starts_with_group_name(&message.content)
        {
            message.content = format!("{}: {}", names.char, message.content);
        }
    };
    let persona = |message: &mut Message| {
        if !names.user.is_empty() && !opens(&message.content, names.user) {
            message.content = format!("{}: {}", names.user, message.content);
        }
    };
    match (message.role, name.as_deref()) {
        (Role::System, Some(EXAMPLE_ASSISTANT)) => character(message),
        (Role::System, Some(EXAMPLE_USER)) => persona(message),
        (Role::System, _) | (_, None) => {}
        (_, Some(speaker)) => {
            if !opens(&message.content, speaker) {
                message.content = format!("{speaker}: {}", message.content);
            }
        }
    }
    if single {
        match message.role {
            Role::Assistant => character(message),
            Role::User => persona(message),
            Role::System | Role::Tool => {}
        }
        message.role = Role::User;
    }
}
