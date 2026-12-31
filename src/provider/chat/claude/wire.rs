//! A request as the Messages API takes it, built the way SillyTavern 1.19.0
//! builds one: `convertClaudeMessages` and `cachingAtDepthForClaude` of
//! `src/prompt-converters.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/prompt-converters.js>)
//! and `sendClaudeRequest` of `src/endpoints/backends/chat-completions.js`.
//! <https://docs.claude.com/en/api/messages>

use std::collections::BTreeSet;

use serde_json::{Map, Value, json};

use crate::prompt::build::chat_completion::examples::{EXAMPLE_ASSISTANT, EXAMPLE_USER};
use crate::provider::backend::{Caching, Effort, Medium, Message, Request, Role};
use crate::provider::chat::openrouter::cache;

/// SillyTavern's `promptPlaceholder`, the user message a prompt of system
/// messages alone is given, since the API takes no request without one.
const PLACEHOLDER: &str = "Let's get started.";

/// What the API takes no empty text for.
const ZERO_WIDTH: &str = "\u{200b}";

/// The least the API lets a model think, and so the least it must be let
/// answer on top of that.
const MIN_THINKING: u32 = 1024;

/// What a request asks of a model that names no reply length.
const DEFAULT_MAX_TOKENS: u32 = 4096;

/// What a model takes, by the families SillyTavern tells apart.
struct Family {
    thinking: bool,
    web_search: bool,
    /// Takes `temperature` or `top_p`, not both.
    limited_sampling: bool,
    /// Takes no sampler settings at all.
    no_sampling: bool,
    /// Turns down a reply the prompt ends on.
    no_prefill: bool,
    /// Thinks as much as an effort asks rather than within a budget.
    adaptive: bool,
    verbosity: bool,
}

impl Family {
    fn of(model: &str) -> Self {
        let starts = |families: &[&str]| {
            families
                .iter()
                .any(|family| model.starts_with(&format!("claude-{family}")))
        };
        let newest = ["claude-fable", "claude-opus-5", "claude-sonnet-5"]
            .iter()
            .any(|family| model.contains(family));
        Self {
            thinking: newest || starts(&["3-7", "opus-4", "sonnet-4", "haiku-4-5"]),
            web_search: newest || starts(&["3-5", "3-7", "opus-4", "sonnet-4", "haiku-4-5"]),
            limited_sampling: starts(&[
                "opus-4-1",
                "sonnet-4-5",
                "haiku-4-5",
                "opus-4-5",
                "opus-4-6",
                "sonnet-4-6",
            ]),
            no_sampling: newest || starts(&["opus-4-7", "opus-4-8"]),
            no_prefill: newest || starts(&["opus-4-6", "sonnet-4-6", "opus-4-7", "opus-4-8"]),
            adaptive: newest || starts(&["opus-4-7", "opus-4-8"]),
            verbosity: newest
                || starts(&["opus-4-5", "opus-4-6", "sonnet-4-6", "opus-4-7", "opus-4-8"]),
        }
    }
}

/// The request body.
pub(super) fn body(request: &Request) -> Value {
    let family = Family::of(&request.model);
    let offered = !request.tools.is_empty();
    let (system, mut messages) = convert(&request.messages, offered);
    mark(&mut messages, &request.caching);
    let mut samplers = Samplers::of(request, &family);
    let thought = think(request, &family, &mut samplers);
    if (thought.config.is_some() || family.no_prefill)
        && let Some(last) = messages.last_mut()
        && last["role"] == "assistant"
    {
        last["role"] = json!("user");
    }
    let mut body = Map::new();
    body.insert("model".into(), json!(request.model));
    body.insert("stream".into(), json!(true));
    if let Some(system) = system_blocks(system, &request.caching) {
        body.insert("system".into(), system);
    }
    let stops: Vec<&String> = request
        .sampling
        .stop
        .iter()
        .filter(|stop| !stop.trim().is_empty())
        .collect();
    if !stops.is_empty() {
        body.insert("stop_sequences".into(), json!(stops));
    }
    if let Some(config) = thought.config {
        body.insert("thinking".into(), config);
    }
    let effort = thought.effort.map(Value::from).or_else(|| {
        request
            .verbosity
            .filter(|_| family.verbosity)
            .map(|verbosity| json!(verbosity))
    });
    if let Some(effort) = effort {
        body.insert("output_config".into(), json!({ "effort": effort }));
    }
    let tools = tool_list(request, &family);
    if !tools.is_empty() {
        body.insert("tools".into(), Value::Array(tools));
        if offered {
            let choice = if request.may_call { "auto" } else { "none" };
            body.insert("tool_choice".into(), json!({ "type": choice }));
        }
    }
    samplers.put(&mut body);
    body.insert("messages".into(), Value::Array(messages));
    Value::Object(body)
}

/// The sampler settings a model takes, and the reply length.
struct Samplers {
    max_tokens: u32,
    temperature: Option<f64>,
    top_p: Option<f64>,
    top_k: Option<u32>,
}

impl Samplers {
    fn of(request: &Request, family: &Family) -> Self {
        let sampling = &request.sampling;
        let mut out = Self {
            max_tokens: sampling.max_tokens.unwrap_or(DEFAULT_MAX_TOKENS),
            temperature: sampling.temperature,
            top_p: sampling.top_p,
            top_k: sampling.top_k.filter(|k| *k > 0),
        };
        if family.limited_sampling {
            if out.top_p.is_some_and(|p| p < 1.0) {
                out.temperature = None;
            } else {
                out.top_p = None;
            }
        }
        if family.no_sampling {
            out.clear();
        }
        out
    }

    fn clear(&mut self) {
        self.temperature = None;
        self.top_p = None;
        self.top_k = None;
    }

    fn put(&self, body: &mut Map<String, Value>) {
        body.insert("max_tokens".into(), json!(self.max_tokens));
        for (key, value) in [
            ("temperature", self.temperature.map(Value::from)),
            ("top_p", self.top_p.map(Value::from)),
            ("top_k", self.top_k.map(Value::from)),
        ] {
            if let Some(value) = value {
                body.insert(key.into(), value);
            }
        }
    }
}

/// What a request asks of the model's thinking: the `thinking` object, and
/// the effort of a model that thinks as much as it is asked.
struct Thought {
    config: Option<Value>,
    effort: Option<&'static str>,
}

/// Whether the Messages API body turns thinking on for `model` with `request`.
pub(super) fn thinks_for(model: &str, request: &Request) -> bool {
    let family = Family::of(model);
    let mut samplers = Samplers::of(request, &family);
    think(request, &family, &mut samplers).config.is_some()
}

/// `calculateClaudeBudgetTokens`, with an effort of none asking for no
/// thinking from a model that thinks within a budget.
fn think(request: &Request, family: &Family, samplers: &mut Samplers) -> Thought {
    let none = Thought {
        config: None,
        effort: None,
    };
    let Some(reasoning) = request.effective_reasoning().filter(|_| family.thinking) else {
        return none;
    };
    match (reasoning.effort, family.adaptive) {
        (Some(effort), true) => {
            samplers.top_k = None;
            let mut config = json!({ "type": "adaptive" });
            if family.no_sampling && reasoning.include {
                config["display"] = json!("summarized");
            }
            Thought {
                config: Some(config),
                effort: Some(match effort {
                    Effort::None | Effort::Low => "low",
                    Effort::Medium => "medium",
                    Effort::High => "high",
                }),
            }
        }
        (None, true) if reasoning.include => Thought {
            config: Some(json!({ "type": "adaptive", "display": "summarized" })),
            effort: None,
        },
        (Some(effort), false) if effort != Effort::None => {
            let share = match effort {
                Effort::Low => 0.1,
                Effort::Medium => 0.25,
                _ => 0.5,
            };
            let budget = ((f64::from(samplers.max_tokens) * share) as u32).max(MIN_THINKING);
            if samplers.max_tokens <= MIN_THINKING {
                samplers.max_tokens += MIN_THINKING;
            }
            samplers.clear();
            Thought {
                config: Some(json!({
                    "type": "enabled",
                    "budget_tokens": budget.min(samplers.max_tokens - 1),
                })),
                effort: None,
            }
        }
        _ => none,
    }
}

/// The system blocks, the last one a cache breakpoint when the system prompt
/// is cached.
fn system_blocks(mut system: Vec<Value>, caching: &Caching) -> Option<Value> {
    if caching.system_prompt
        && let Some(last) = system.last_mut()
    {
        last["cache_control"] = control(caching);
    }
    (!system.is_empty()).then_some(Value::Array(system))
}

/// The tools, web search first when the model searches, and the last of the
/// request's own a cache breakpoint when the system prompt is cached, as the
/// tools come before it in the cached prefix.
fn tool_list(request: &Request, family: &Family) -> Vec<Value> {
    let mut tools = tools(request);
    if request.caching.system_prompt
        && let Some(last) = tools.last_mut()
    {
        last["cache_control"] = control(&request.caching);
    }
    if request.web_search && family.web_search {
        tools.insert(
            0,
            json!({ "type": "web_search_20250305", "name": "web_search" }),
        );
    }
    tools
}

fn control(caching: &Caching) -> Value {
    json!({ "type": "ephemeral", "ttl": caching.lifetime })
}

fn tools(request: &Request) -> Vec<Value> {
    request
        .tools
        .iter()
        .map(|tool| {
            json!({
                "name": tool.name,
                "description": tool.description,
                "input_schema": tool.parameters,
            })
        })
        .collect()
}

/// The indices in `messages` where this wire format places cache breakpoints:
/// the last non-blank leading system message and the last source message of
/// each merged turn selected by `caching.at_depth`.
pub(crate) fn breakpoints(messages: &[Message], caching: &Caching) -> BTreeSet<usize> {
    let mut out = BTreeSet::new();
    let leading = messages
        .iter()
        .take_while(|message| message.role == Role::System)
        .count();
    if caching.system_prompt
        && let Some(last) = (0..leading)
            .rev()
            .find(|&index| !messages[index].content.trim().is_empty())
    {
        out.insert(last);
    }
    if let Some(depth) = caching.at_depth {
        let mut merged: Vec<(Role, usize)> = Vec::new();
        for (offset, message) in messages[leading..].iter().enumerate() {
            let index = leading + offset;
            let role = if message.role == Role::Assistant {
                Role::Assistant
            } else {
                Role::User
            };
            match merged.last_mut() {
                Some((last_role, last_index)) if *last_role == role => *last_index = index,
                _ => merged.push((role, index)),
            }
        }
        let roles: Vec<Role> = merged.iter().map(|(role, _)| *role).collect();
        for turn_index in cache::at_depth(&roles, depth) {
            out.insert(merged[turn_index].1);
        }
    }
    out
}

/// The system blocks the prompt opens with, and the messages after them with
/// one role to a run.
fn convert(messages: &[Message], offered: bool) -> (Vec<Value>, Vec<Value>) {
    let leading = messages
        .iter()
        .take_while(|message| message.role == Role::System)
        .count();
    let system = messages[..leading]
        .iter()
        .filter(|message| !message.content.trim().is_empty())
        .map(|message| json!({ "type": "text", "text": message.content }))
        .collect();
    let mut turns: Vec<(&'static str, Vec<Value>)> = messages[leading..]
        .iter()
        .map(|message| turn(message, offered))
        .collect();
    if turns.is_empty() {
        turns.push(("user", vec![text(PLACEHOLDER)]));
    }
    move_pictures(&mut turns);
    let mut merged: Vec<(&'static str, Vec<Value>)> = Vec::new();
    for (role, blocks) in turns {
        match merged.last_mut() {
            Some((last, held)) if *last == role => held.extend(blocks),
            _ => merged.push((role, blocks)),
        }
    }
    let messages = merged
        .into_iter()
        .map(|(role, content)| json!({ "role": role, "content": content }))
        .collect();
    (system, messages)
}

fn text(text: &str) -> Value {
    let text = if text.trim().is_empty() {
        ZERO_WIDTH
    } else {
        text
    };
    json!({ "type": "text", "text": text })
}

/// One message as a role and its blocks. A name the API has no field for
/// goes before the text, as SillyTavern writes it, but for the example
/// names, which name no one.
fn turn(message: &Message, offered: bool) -> (&'static str, Vec<Value>) {
    let named = message
        .name
        .as_deref()
        .filter(|name| {
            ![EXAMPLE_USER, EXAMPLE_ASSISTANT].contains(name) && message.role != Role::System
        })
        .filter(|name| !message.content.starts_with(&format!("{name}: ")));
    let content = match named {
        Some(name) => format!("{name}: {}", message.content),
        None => message.content.clone(),
    };
    let mut blocks = Vec::new();
    match message.role {
        Role::Tool => {
            let id = message.tool_call_id.clone().unwrap_or_default();
            blocks.push(if offered {
                json!({ "type": "tool_result", "tool_use_id": id, "content": content })
            } else {
                text(&content)
            });
            return ("user", blocks);
        }
        Role::Assistant if !message.tool_calls.is_empty() => {
            if !message.content.is_empty() {
                blocks.push(text(&content));
            }
            for call in &message.tool_calls {
                let input: Value =
                    serde_json::from_str(&call.arguments).unwrap_or_else(|_| json!({}));
                blocks.push(if offered {
                    json!({ "type": "tool_use", "id": call.id, "name": call.name, "input": input })
                } else {
                    text(&input.to_string())
                });
            }
        }
        _ => blocks.push(text(&content)),
    }
    blocks.extend(message.media.iter().filter_map(picture));
    let role = if message.role == Role::Assistant {
        "assistant"
    } else {
        "user"
    };
    (role, blocks)
}

/// A picture as a base64 block. The API takes no video and no sound.
fn picture(medium: &Medium) -> Option<Value> {
    let Medium::Image { url, .. } = medium else {
        return None;
    };
    let (header, data) = url.strip_prefix("data:")?.split_once(',')?;
    let media_type = header.split(';').next()?;
    Some(json!({
        "type": "image",
        "source": { "type": "base64", "media_type": media_type, "data": data },
    }))
}

/// The API takes pictures from the user alone, so a picture in a reply moves
/// to the user message after it, or to a new one.
fn move_pictures(turns: &mut Vec<(&'static str, Vec<Value>)>) {
    let mut index = 0;
    while index < turns.len() {
        if turns[index].0 == "assistant" {
            let (pictures, rest): (Vec<Value>, Vec<Value>) = std::mem::take(&mut turns[index].1)
                .into_iter()
                .partition(|block| block["type"] == "image");
            turns[index].1 = rest;
            if !pictures.is_empty() {
                match turns[index + 1..]
                    .iter()
                    .position(|(role, _)| *role == "user")
                {
                    Some(offset) => turns[index + 1 + offset].1.extend(pictures),
                    None => turns.insert(index + 1, ("user", pictures)),
                }
            }
        }
        index += 1;
    }
}

/// Marks the last block of the messages at the cache depth.
fn mark(messages: &mut [Value], caching: &Caching) {
    let Some(depth) = caching.at_depth else {
        return;
    };
    let roles: Vec<Role> = messages
        .iter()
        .map(|message| {
            if message["role"] == "assistant" {
                Role::Assistant
            } else {
                Role::User
            }
        })
        .collect();
    for index in cache::at_depth(&roles, depth) {
        if let Some(last) = messages[index]["content"]
            .as_array_mut()
            .and_then(|blocks| blocks.last_mut())
        {
            last["cache_control"] = control(caching);
        }
    }
}
