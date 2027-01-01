//! Cache breakpoints, for the models that cache only the prefix a request
//! marks. They go where SillyTavern puts them for OpenRouter:
//! `cachingAtDepthForOpenRouterClaude` in `src/prompt-converters.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/prompt-converters.js>),
//! as a `cache_control` part of the message's content.
//! <https://openrouter.ai/docs/features/prompt-caching>

use std::collections::BTreeSet;

use crate::provider::backend::{Caching, Detail, Lifetime, Medium, Message, Role, ToolCall};

/// The models OpenRouter passes `cache_control` on to. Others cache a stable
/// prefix by themselves, or not at all, and are sent no breakpoint.
const MARKED: &str = "anthropic/";

/// Whether `model` caches only the prefix a request marks.
pub fn marks(model: &str) -> bool {
    model.starts_with(MARKED)
}

/// Whether `message` carries non-blank text that Anthropic accepts a
/// `cache_control` marker on.
fn markable(message: &Message) -> bool {
    !message.content.trim().is_empty()
}

/// The newest message at or before `at` (down to `floor`) that can carry a
/// `cache_control` marker.
fn nearest_markable(messages: &[Message], at: usize, floor: usize) -> Option<usize> {
    (floor..=at).rev().find(|&index| markable(&messages[index]))
}

/// The indices of the messages that end a cached prefix.
///
/// The system prompt's breakpoint goes on the last markable system message the
/// request opens with, so that the whole run of them is cached together.
pub fn breakpoints(messages: &[Message], caching: &Caching) -> BTreeSet<usize> {
    let mut out = BTreeSet::new();
    let leading = messages
        .iter()
        .take_while(|message| message.role == Role::System)
        .count();
    if caching.system_prompt
        && let Some(last) = leading
            .checked_sub(1)
            .and_then(|last| nearest_markable(messages, last, 0))
    {
        out.insert(last);
    }
    if let Some(depth) = caching.at_depth {
        let roles: Vec<Role> = messages[leading..]
            .iter()
            .map(|message| message.role)
            .collect();
        for index in at_depth(&roles, depth) {
            if let Some(target) = nearest_markable(messages, leading + index, leading) {
                out.insert(target);
            }
        }
    }
    out
}

/// Walking back from the newest message, past a reply the prompt ends on, the
/// newest message of the `depth`th run of one role and of the `depth + 2`th.
/// Everything but a reply counts as the user's, so that an instruction after
/// the history or a tool's result opens no run of its own.
/// A turn adds a user message and a reply, so the deeper mark lands where this
/// turn's shallower one did, and the next request reads what this one wrote.
pub(crate) fn at_depth(roles: &[Role], depth: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut runs = 0;
    let mut previous = None;
    let newest_first = roles
        .iter()
        .enumerate()
        .rev()
        .skip_while(|(_, role)| **role == Role::Assistant);
    for (index, role) in newest_first {
        let replied = *role == Role::Assistant;
        if previous == Some(replied) {
            continue;
        }
        if runs == depth || runs == depth + 2 {
            out.push(index);
        }
        if runs == depth + 2 {
            break;
        }
        runs += 1;
        previous = Some(replied);
    }
    out
}

/// A message as the request body carries it: its text alone, or a list of
/// parts when it carries media or a breakpoint, the text first as
/// SillyTavern's `Message.addImage` in `public/scripts/openai.js` puts it.
/// <https://openrouter.ai/docs/features/multimodal/overview>
#[derive(serde::Serialize)]
pub(crate) struct Sent<'a> {
    role: Role,
    #[serde(skip_serializing_if = "Option::is_none")]
    content: Option<Content<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<&'a str>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tool_calls: Vec<Called<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tool_call_id: Option<&'a str>,
}

/// A tool call as the request carries it back to the model.
/// <https://openrouter.ai/docs/features/tool-calling>
#[derive(serde::Serialize)]
struct Called<'a> {
    id: &'a str,
    #[serde(rename = "type")]
    kind: &'static str,
    function: Function<'a>,
}

#[derive(serde::Serialize)]
struct Function<'a> {
    name: &'a str,
    arguments: &'a str,
}

fn called(call: &ToolCall) -> Called<'_> {
    Called {
        id: &call.id,
        kind: "function",
        function: Function {
            name: &call.name,
            arguments: &call.arguments,
        },
    }
}

#[derive(serde::Serialize)]
#[serde(untagged)]
enum Content<'a> {
    Plain(&'a str),
    Parts(Vec<Part<'a>>),
}

#[derive(serde::Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Part<'a> {
    Text {
        text: &'a str,
        #[serde(skip_serializing_if = "Option::is_none")]
        cache_control: Option<Control>,
    },
    ImageUrl {
        image_url: Url<'a>,
    },
    VideoUrl {
        video_url: Url<'a>,
    },
    InputAudio {
        input_audio: Audio<'a>,
    },
}

#[derive(serde::Serialize)]
struct Url<'a> {
    url: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    detail: Option<Detail>,
}

#[derive(serde::Serialize)]
struct Audio<'a> {
    data: &'a str,
    format: &'a str,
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
        .map(|(index, message)| {
            let mark = marked.contains(&index);
            let bare = message.content.is_empty() && !message.tool_calls.is_empty();
            Sent {
                role: message.role,
                name: message.name.as_deref(),
                tool_calls: message.tool_calls.iter().map(called).collect(),
                tool_call_id: message.tool_call_id.as_deref(),
                content: (!bare).then(|| {
                    if !mark && message.media.is_empty() {
                        Content::Plain(&message.content)
                    } else {
                        let text = (mark || !message.content.is_empty()).then(|| Part::Text {
                            text: &message.content,
                            cache_control: mark.then_some(Control {
                                kind: "ephemeral",
                                ttl: caching.lifetime,
                            }),
                        });
                        Content::Parts(
                            text.into_iter()
                                .chain(message.media.iter().map(part))
                                .collect(),
                        )
                    }
                }),
            }
        })
        .collect()
}

fn part(medium: &Medium) -> Part<'_> {
    match medium {
        Medium::Image { url, detail } => Part::ImageUrl {
            image_url: Url {
                url,
                detail: Some(*detail),
            },
        },
        Medium::Video { url } => Part::VideoUrl {
            video_url: Url { url, detail: None },
        },
        Medium::Audio { data, format } => Part::InputAudio {
            input_audio: Audio { data, format },
        },
    }
}
