use std::borrow::Cow;

use super::stored::Reasoning;
use super::template::Settings;
use crate::format::chat::Chat;
use crate::prompt::build::chat_completion::history::narrator;
use crate::prompt::build::tools::stored::Invocation;
use crate::prompt::macros::context::Context;
use crate::prompt::macros::context::variables::Variables;
use crate::prompt::macros::engine::evaluate;
use crate::prompt::regex::script::Placement;
use crate::prompt::regex::scripts::{At, Scripts, Stage};

/// What a turn puts earlier reasoning back into the chat with.
pub struct Turn<'a> {
    pub settings: &'a Settings,
    /// The scripts the reasoning runs through on its way into the prompt.
    pub scripts: &'a Scripts,
    pub context: &'a Context,
    /// Whether the turn continues the newest message.
    pub continuing: bool,
    /// How many changes of role from the prompt's end the cached prefix
    /// starts, when the turn keeps that prefix as it was sent before.
    pub cache_depth: Option<usize>,
}

/// `chat` with the reasoning of its newest messages written into their text
/// as the template frames it, as `PromptReasoning` and the loop over
/// `coreChat` in `Generate` of `public/script.js` do it for both kinds of API.
///
/// With [`Settings::add_to_prompts`] on, the newest messages that keep
/// reasoning bring it back, up to [`Settings::max_additions`] of them, each as
/// prefix, reasoning, suffix and separator ahead of its text. A message the
/// prompt leaves out, being hidden, brings none. A turn that continues a
/// message brings that message's reasoning back whatever the settings say;
/// when the message holds no text yet, it ends on the prefix and the
/// reasoning, so the model goes on reasoning where it stopped.
///
/// A message [`Turn::cache_depth`] changes of role from the end, or further,
/// brings none either: the reasoning it brought while it was newer would
/// leave the text the provider cached.
///
/// The chat itself is left alone; what comes back is a copy to build the
/// prompt from, or the chat itself when no reasoning was added.
#[must_use]
pub fn add<'a>(chat: &'a Chat, turn: &Turn<'_>, variables: &mut Variables) -> Cow<'a, Chat> {
    let mut copy: Option<Chat> = None;
    let taken: Vec<usize> = (0..chat.len())
        .filter(|&index| chat.message(index).is_some_and(|message| !message.hidden()))
        .collect();
    let newest =
        i64::try_from(taken.len()).unwrap_or(i64::MAX) - if turn.continuing { 2 } else { 1 };
    let mut added = 0;
    let mut runs = Runs::default();
    for (position, &index) in taken.iter().enumerate().rev() {
        let prefixing = turn.continuing && position + 1 == taken.len();
        let newer = taken.get(position + 1).copied().unwrap_or(chat.len());
        let depth = runs.reach(chat, index, newer);
        let open = turn.settings.add_to_prompts
            && added < turn.settings.max_additions
            && turn.cache_depth.is_none_or(|limit| depth < limit);
        if !prefixing && !open {
            break;
        }
        let Some(message) = chat.message(index) else {
            continue;
        };
        let Some(reasoning) = Reasoning::of(&message) else {
            continue;
        };
        let at = At {
            placement: Placement::Reasoning,
            stage: Stage::Prompt,
            depth: Some(newest - i64::try_from(position).unwrap_or(i64::MAX)),
            edit: false,
            character: None,
        };
        let reasoning = turn
            .scripts
            .apply(&reasoning.text, &at, turn.context, variables);
        if reasoning.is_empty() {
            continue;
        }
        added += 1;
        let text = framed(message.text(), &reasoning, prefixing, turn, variables);
        let _ = copy.get_or_insert_with(|| chat.clone()).edit(index, &text);
    }
    copy.map_or(Cow::Borrowed(chat), Cow::Owned)
}

/// The changes of role met so far, walking back from the prompt's end. The
/// end counts as the user's, whose run the instructions after the history
/// join.
#[derive(Default)]
struct Runs {
    passed: usize,
    in_reply: bool,
}

impl Runs {
    fn enter(&mut self, reply: bool) {
        self.passed += usize::from(self.in_reply != reply);
        self.in_reply = reply;
    }

    /// How many changes of role from the end the message at `index` stands,
    /// past the tool calls, each sent as a reply and its results, that the
    /// chat keeps hidden between it and the message at `newer`.
    fn reach(&mut self, chat: &Chat, index: usize, newer: usize) -> usize {
        for _ in (index + 1..newer).filter(|&between| calls_tools(chat, between)) {
            self.enter(false);
            self.enter(true);
        }
        let message = chat.message(index);
        self.enter(
            message.is_some_and(|message| !message.speaker().is_user() && !narrator(&message)),
        );
        self.passed
    }
}

fn calls_tools(chat: &Chat, index: usize) -> bool {
    chat.message(index)
        .and_then(|message| message.extra().map(Invocation::read))
        .is_some_and(|calls| !calls.is_empty())
}

/// `addToMessage`: the reasoning in the template's frame ahead of `text`.
fn framed(
    text: &str,
    reasoning: &str,
    prefixing: bool,
    turn: &Turn<'_>,
    variables: &mut Variables,
) -> String {
    let template = &turn.settings.template;
    let prefix = evaluate(&template.prefix, turn.context, variables);
    if prefixing && text.is_empty() {
        return format!("{prefix}{reasoning}");
    }
    let suffix = evaluate(&template.suffix, turn.context, variables);
    let separator = evaluate(&template.separator, turn.context, variables);
    format!("{prefix}{reasoning}{suffix}{separator}{text}")
}
