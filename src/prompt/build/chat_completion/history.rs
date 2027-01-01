//! The chat's own messages, and the texts injected between them.
//!
//! Follows `setOpenAIMessages` and `populationInjectionPrompts` of
//! SillyTavern's `public/scripts/openai.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/openai.js>).

use serde_json::Value;

use super::collection::{DEFAULT_ORDER, Entry};
use super::message::{Budget, Message, Role, Source};
use super::settings::Names;
use crate::format::chat::Chat;
use crate::prompt::build::tools::stored::Invocation;
use crate::prompt::injection::prompts::Prompts;
use crate::prompt::macros::context::Context;
use crate::prompt::macros::context::variables::Variables;
use crate::prompt::tokens::TokenCounter;

/// `MAX_INJECTION_DEPTH`: as deep as `populationInjectionPrompts` looks.
const MAX_DEPTH: i64 = 10_000;

/// What joins the assistant prefill to the message it goes before.
const PREFILL_SEPARATOR: &str = "\n\n";

/// The longest `name` the chat completion API takes.
const NAME_LIMIT: usize = 64;

/// The separator one depth's texts are joined with.
const SEPARATOR: &str = "\n";

/// `system_message_types.NARRATOR`: a message the character did not speak,
/// which goes in as the system's turn.
const NARRATOR: &str = "narrator";

/// The three roles of one depth, in the order `populationInjectionPrompts`
/// pushes them. The messages are newest first while they are spliced in, so
/// the system's note ends up closest to the turn the model answers.
const ROLES: [Role; 3] = [Role::System, Role::User, Role::Assistant];

/// Who the chat's speakers are, for the names a message carries.
pub(super) struct Speakers<'a> {
    pub(super) names: Names,
    /// The persona's name, `name1`.
    pub(super) user: &'a str,
    pub(super) in_group: bool,
}

/// What the chat sends, oldest message first: every message that is not hidden
/// from the prompt, as `coreChat` filters them, with its speaker's name where
/// `names_behavior` puts it and each `\r` dropped.
///
/// With `tools` on, a message that keeps tool calls goes in as those calls,
/// hidden or not, as `coreChat` lets it through when tool calling is on.
pub(super) fn of_chat(
    chat: &Chat,
    speakers: &Speakers<'_>,
    tools: bool,
    counter: &TokenCounter,
    model: &str,
) -> Vec<Message> {
    (0..chat.len())
        .filter_map(|index| chat.message(index).map(|message| (index, message)))
        .filter_map(|(index, message)| {
            let calls = if tools {
                message.extra().map(Invocation::read).unwrap_or_default()
            } else {
                Vec::new()
            };
            if !calls.is_empty() {
                return Some(Message::invoked(calls, index, counter, model));
            }
            if message.hidden() {
                return None;
            }
            let narrator = narrator(&message);
            let role = if narrator {
                Role::System
            } else if message.speaker().is_user() {
                Role::User
            } else {
                Role::Assistant
            };
            let name = *message.speaker().name();
            let other = name != speakers.user;
            let prefixed = match speakers.names {
                Names::Default => {
                    (speakers.in_group && other) || (message.force_avatar() && other && !narrator)
                }
                Names::Content => !narrator,
                Names::None | Names::Completion => false,
            };
            let text = if prefixed {
                format!("{name}: {}", message.text())
            } else {
                message.text().to_owned()
            }
            .replace('\r', "");
            let source = Source::ChatMessage(index);
            Some(if speakers.names == Names::Completion && !name.is_empty() {
                Message::named(role, text, &sanitized(name), source, counter, model)
            } else {
                Message::new(role, text, source, counter, model)
            })
        })
        .collect()
}

/// Whether the message is one of the chat's that sends media, which go with it
/// once the request is made.
pub(super) fn carries_media(message: &Message, chat: &Chat) -> bool {
    let Source::ChatMessage(index) = message.source else {
        return false;
    };
    chat.message(index).is_some_and(|found| {
        let attached = found.attachments();
        attached.inline && !attached.media.is_empty()
    })
}

/// `sanitizeName` of `public/scripts/PromptManager.js`: the API takes a name of
/// up to 64 letters, digits and underscores, so every other character becomes
/// an underscore. Its regular expression runs over UTF-16, so a character
/// outside the Basic Multilingual Plane becomes two.
fn sanitized(name: &str) -> String {
    let mut out = String::new();
    for letter in name.chars() {
        if letter.is_ascii_alphanumeric() || letter == '_' {
            out.push(letter);
        } else {
            out.extend(std::iter::repeat_n('_', letter.len_utf16()));
        }
    }
    out.chars().take(NAME_LIMIT).collect()
}

/// `chat` with every text that picked a depth spliced in at it: the preset's
/// own prompts that go in among the messages, and the extension prompts the
/// author's note, the character's depth prompt, the persona's description and
/// the world info raise.
///
/// A depth of zero goes below the newest message, one above it, and so on. A
/// depth past the end of the chat goes at the oldest end, which is where
/// JavaScript's `splice` puts an index past the length.
///
/// The texts of one depth are grouped by their injection order, highest group
/// first, and within a group by role. Only the default order group carries the
/// extension prompts, as `populationInjectionPrompts` has it.
pub(super) fn inject(
    absolute: &[&Entry],
    prompts: &Prompts,
    chat: Vec<Message>,
    context: &Context,
    variables: &mut Variables,
    counter: &TokenCounter,
    model: &str,
) -> Vec<Message> {
    let mut newest_first: Vec<Message> = chat.into_iter().rev().collect();
    let mut inserted = 0;
    for depth in depths(absolute, prompts) {
        let here: Vec<&&Entry> = absolute
            .iter()
            .filter(|entry| entry.depth == depth && !entry.text.is_empty())
            .collect();
        let mut block = Vec::new();
        for order in orders(&here) {
            for role in ROLES {
                let mine: Vec<&&Entry> = here
                    .iter()
                    .filter(|entry| entry.order == order && entry.role == role)
                    .copied()
                    .collect();
                let own = mine
                    .iter()
                    .map(|entry| entry.text.as_str())
                    .collect::<Vec<_>>()
                    .join(SEPARATOR);
                let raised = if order == DEFAULT_ORDER {
                    prompts.at_depth(depth, role.injected(), context, variables)
                } else {
                    String::new()
                };
                let keys = if order == DEFAULT_ORDER {
                    prompts.keys_at_depth(depth, role.injected())
                } else {
                    Vec::new()
                };
                let text = [own.trim(), raised.trim()]
                    .into_iter()
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
                    .join(SEPARATOR);
                if text.is_empty() {
                    continue;
                }
                let parts = mine
                    .iter()
                    .map(|entry| entry.identifier.clone())
                    .chain(keys.into_iter().map(str::to_owned))
                    .collect();
                block.push(Message::new(
                    role,
                    text,
                    Source::AtDepth { depth, parts },
                    counter,
                    model,
                ));
            }
        }
        if block.is_empty() {
            continue;
        }
        let at = usize::try_from(depth)
            .unwrap_or(usize::MAX)
            .saturating_add(inserted)
            .min(newest_first.len());
        inserted += block.len();
        newest_first.splice(at..at, block);
    }
    newest_first.reverse();
    newest_first
}

/// The budget-aware part of `populateChatHistory`: the newest messages that
/// still fit, oldest first.
///
/// `send_if_empty` goes in below the newest message when the character spoke
/// it, so that the model is answering the user.
///
/// A history that does not fit whole is cut where the oldest kept message's
/// index is a multiple of `step`, so the start stays put for many turns and
/// the prefix ahead of it stays cached. SillyTavern keeps every message that
/// fits, which is a `step` of 1 or 0, and moves the start on every turn. The
/// messages the step drops keep their tokens taken, so that what is weighed
/// after the history, the dialogue examples among them, sees the budget it
/// would see without the step and does not come and go as the cut moves.
pub(super) fn fitting(
    messages: &[Message],
    send_if_empty: &str,
    step: usize,
    budget: &mut Budget,
    counter: &TokenCounter,
    model: &str,
) -> Vec<Message> {
    let mut empty = None;
    if let Some(newest) = messages.last()
        && newest.role == Role::Assistant
        && !send_if_empty.is_empty()
    {
        let message = Message::new(
            Role::User,
            send_if_empty.to_owned(),
            Source::EmptyUserMessage,
            counter,
            model,
        );
        if budget.affords(message.tokens) {
            budget.take(message.tokens);
            empty = Some(message);
        }
    }
    let mut start = messages.len();
    while let Some(older) = start.checked_sub(1)
        && budget.affords(messages[older].tokens)
    {
        budget.take(messages[older].tokens);
        start = older;
    }
    let stepped = stepped(start, step, messages.len());
    messages[stepped..]
        .iter()
        .cloned()
        .flat_map(|message| message.expanded(counter, model))
        .chain(empty)
        .collect()
}

/// `start` moved up to the next multiple of `step`, unless nothing was cut or
/// that would cut every message.
fn stepped(start: usize, step: usize, len: usize) -> usize {
    if start == 0 || step <= 1 {
        return start;
    }
    let rounded = start.div_ceil(step).saturating_mul(step);
    if rounded >= len { start } else { rounded }
}

/// The message to continue as the request's last message, with `prefill`
/// in front of it when there is one.
pub(super) fn prefilled(
    message: Message,
    prefill: &str,
    counter: &TokenCounter,
    model: &str,
) -> Message {
    let text = [prefill, message.text.as_str()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(PREFILL_SEPARATOR);
    let source = match message.source {
        Source::ChatMessage(index) => Source::ContinuePrefill(index),
        other => other,
    };
    match message.name {
        Some(name) => Message::named(message.role, text, &name, source, counter, model),
        None => Message::new(message.role, text, source, counter, model),
    }
}

fn depths(absolute: &[&Entry], prompts: &Prompts) -> Vec<i64> {
    let mut depths: Vec<i64> = absolute
        .iter()
        .filter(|entry| !entry.text.is_empty())
        .map(|entry| entry.depth)
        .filter(|depth| (0..=MAX_DEPTH).contains(depth))
        .chain(prompts.depths())
        .collect();
    depths.sort_unstable();
    depths.dedup();
    depths
}

/// The injection orders of one depth, highest first, with the default order
/// always among them because that is the group the extension prompts join.
fn orders(here: &[&&Entry]) -> Vec<i64> {
    let mut orders: Vec<i64> = here.iter().map(|entry| entry.order).collect();
    orders.push(DEFAULT_ORDER);
    orders.sort_unstable_by(|left, right| right.cmp(left));
    orders.dedup();
    orders
}

/// Whether the message goes in as the system's turn.
pub(in crate::prompt::build) fn narrator(message: &crate::format::chat::Message<'_>) -> bool {
    message
        .extra()
        .and_then(|extra| extra.get("type"))
        .and_then(Value::as_str)
        == Some(NARRATOR)
}
