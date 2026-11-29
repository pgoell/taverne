//! Cache breakpoints, for the models that cache only the prefix a request
//! marks. They go where SillyTavern puts them for OpenRouter:
//! `cachingAtDepthForOpenRouterClaude` in `src/prompt-converters.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/prompt-converters.js>),
//! as a `cache_control` part of the message's content.
//! <https://openrouter.ai/docs/features/prompt-caching>

use std::collections::BTreeSet;

use crate::provider::backend::{Caching, Lifetime, Message, Role};

/// The models OpenRouter passes `cache_control` on to. Others cache a stable
/// prefix by themselves, or not at all, and are sent no breakpoint.
const MARKED: &str = "anthropic/";

/// Whether `model` caches only the prefix a request marks.
pub fn marks(model: &str) -> bool {
    model.starts_with(MARKED)
}

/// The indices of the messages that end a cached prefix.
///
/// The system prompt's breakpoint goes on the last of the system messages the
/// request opens with, so that the whole run of them is cached together.
pub fn breakpoints(messages: &[Message], caching: &Caching) -> BTreeSet<usize> {
    let mut out = BTreeSet::new();
    if caching.system_prompt {
        let leading = messages
            .iter()
            .take_while(|message| message.role == Role::System)
            .count();
        if let Some(last) = leading.checked_sub(1) {
            out.insert(last);
        }
    }
    if let Some(depth) = caching.at_depth {
        out.extend(at_depth(messages, depth));
    }
    out
}

/// Walking back from the newest message, past a reply the prompt ends on, the
/// newest message of the `depth`th run of one role and of the `depth + 2`th.
/// A turn adds a user message and a reply, so the deeper mark lands where this
/// turn's shallower one did, and the next request reads what this one wrote.
fn at_depth(messages: &[Message], depth: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut runs = 0;
    let mut previous = None;
    let newest_first = messages
        .iter()
        .enumerate()
        .rev()
        .skip_while(|(_, message)| message.role == Role::Assistant);
    for (index, message) in newest_first {
        if previous == Some(message.role) {
            continue;
        }
        if runs == depth || runs == depth + 2 {
            out.push(index);
        }
        if runs == depth + 2 {
            break;
        }
        runs += 1;
        previous = Some(message.role);
    }
    out
}

/// A message as the request body carries it.
#[derive(serde::Serialize)]
pub(crate) struct Sent<'a> {
    role: Role,
    content: Content<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<&'a str>,
}

#[derive(serde::Serialize)]
#[serde(untagged)]
enum Content<'a> {
    Plain(&'a str),
    Marked([Part<'a>; 1]),
}

#[derive(serde::Serialize)]
struct Part<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    text: &'a str,
    cache_control: Control,
}

#[derive(serde::Serialize)]
struct Control {
    #[serde(rename = "type")]
    kind: &'static str,
    ttl: Lifetime,
}

/// The messages, each breakpoint among them marked when `model` takes one.
pub(crate) fn sent<'a>(model: &str, messages: &'a [Message], caching: &Caching) -> Vec<Sent<'a>> {
    let marked = if marks(model) {
        breakpoints(messages, caching)
    } else {
        BTreeSet::new()
    };
    messages
        .iter()
        .enumerate()
        .map(|(index, message)| Sent {
            role: message.role,
            name: message.name.as_deref(),
            content: if marked.contains(&index) {
                Content::Marked([Part {
                    kind: "text",
                    text: &message.content,
                    cache_control: Control {
                        kind: "ephemeral",
                        ttl: caching.lifetime,
                    },
                }])
            } else {
                Content::Plain(&message.content)
            },
        })
        .collect()
}
