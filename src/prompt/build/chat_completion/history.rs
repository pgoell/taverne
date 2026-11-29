//! The chat's own messages, and the texts injected between them.
//!
//! Follows `setOpenAIMessages` and `populationInjectionPrompts` of
//! SillyTavern's `public/scripts/openai.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/openai.js>).

use serde_json::Value;

use super::collection::{DEFAULT_ORDER, Entry};
use super::message::{Budget, Message, Role, Source};
use crate::format::chat::Chat;
use crate::prompt::injection::prompts::Prompts;
use crate::prompt::macros::context::Context;
use crate::prompt::macros::context::variables::Variables;
use crate::prompt::tokens::TokenCounter;

/// `MAX_INJECTION_DEPTH`: as deep as `populationInjectionPrompts` looks.
const MAX_DEPTH: i64 = 10_000;

/// The separator one depth's texts are joined with.
const SEPARATOR: &str = "\n";

/// `system_message_types.NARRATOR`: a message the character did not speak,
/// which goes in as the system's turn.
const NARRATOR: &str = "narrator";

/// The three roles of one depth, in the order `populationInjectionPrompts`
/// pushes them. The messages are newest first while they are spliced in, so
/// the system's note ends up closest to the turn the model answers.
const ROLES: [Role; 3] = [Role::System, Role::User, Role::Assistant];

/// `character_names_behavior` of `public/scripts/openai.js`: where a
/// message's speaker is named.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Names {
    /// `NONE`: nowhere.
    None,
    /// `DEFAULT`: in front of the text of a group member's message, and of a
    /// message that shows a picture of its own.
    #[default]
    Default,
    /// `COMPLETION`: in the message's `name`, which the request to OpenRouter
    /// leaves out, so nowhere here.
    Completion,
    /// `CONTENT`: in front of every message's text but a narrator's.
    Content,
}

impl Names {
    /// The setting the number `names_behavior` holds, `DEFAULT` for one
    /// SillyTavern does not know.
    #[must_use]
    pub fn of_number(number: i64) -> Self {
        match number {
            -1 => Self::None,
            1 => Self::Completion,
            2 => Self::Content,
            _ => Self::Default,
        }
    }
}

/// Who the chat's messages are named after, as `setOpenAIMessages` decides.
pub(super) struct Speakers<'a> {
    pub(super) names: Names,
    /// Whether the chat is a group's.
    pub(super) group: bool,
    /// The persona's name, whose messages a group chat leaves unnamed.
    pub(super) user: &'a str,
}

impl Speakers<'_> {
    /// `text` with its speaker's name in front, where the setting puts it.
    fn named(&self, message: &crate::format::chat::Message<'_>, text: String) -> String {
        let name = *message.speaker().name();
        let narrated = narrator(message);
        let shown = match self.names {
            Names::None | Names::Completion => false,
            Names::Default => {
                name != self.user && (self.group || (message.forces_avatar() && !narrated))
            }
            Names::Content => !narrated,
        };
        if shown {
            format!("{name}: {text}")
        } else {
            text
        }
    }
}

/// What the chat sends, oldest message first: every message that is not hidden
/// from the prompt, as `coreChat` filters them, named as `speakers` says, with
/// each `\r` dropped.
pub(super) fn of_chat(
    chat: &Chat,
    speakers: &Speakers<'_>,
    counter: &TokenCounter,
    model: &str,
) -> Vec<Message> {
    (0..chat.len())
        .filter_map(|index| chat.message(index).map(|message| (index, message)))
        .filter(|(_, message)| !message.hidden())
        .map(|(index, message)| {
            let role = if narrator(&message) {
                Role::System
            } else if message.speaker().is_user() {
                Role::User
            } else {
                Role::Assistant
            };
            let text = speakers.named(&message, message.text().to_owned());
            Message::new(
                role,
                text.replace('\r', ""),
                Source::ChatMessage(index),
                counter,
                model,
            )
        })
        .collect()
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
    let Some(deepest) = deepest(absolute, prompts) else {
        newest_first.reverse();
        return newest_first;
    };
    let mut inserted = 0;
    for depth in 0..=deepest {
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
    messages[stepped..].iter().cloned().chain(empty).collect()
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

/// How deep the pass has to look: the deepest text that picked a depth. Past
/// that, SillyTavern's loop finds nothing at every remaining depth.
fn deepest(absolute: &[&Entry], prompts: &Prompts) -> Option<i64> {
    let own = absolute
        .iter()
        .filter(|entry| !entry.text.is_empty())
        .map(|entry| entry.depth.min(MAX_DEPTH))
        .filter(|depth| *depth >= 0)
        .max();
    own.into_iter().chain(prompts.deepest()).max()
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

fn narrator(message: &crate::format::chat::Message<'_>) -> bool {
    message
        .extra()
        .and_then(|extra| extra.get("type"))
        .and_then(Value::as_str)
        == Some(NARRATOR)
}
