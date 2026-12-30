//! The provider request made from a built prompt, whichever provider takes it.
//!
//! Follows `createGenerationParameters` and `getReasoningEffort` of
//! SillyTavern's `public/scripts/openai.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/openai.js>)
//! and the OpenRouter branch of `/generate` in
//! `src/endpoints/backends/chat-completions.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/backends/chat-completions.js>),
//! which applies the post-processing before it sends the messages on. The
//! request [`request`] makes is not post-processed yet: the caller runs
//! [`processing::process`] once the messages hold everything they carry.
//!
//! The changes SillyTavern makes for one model family, such as the samplers it
//! drops for OpenAI's reasoning models, are not made here.

/// Where a prompt stops starting with the one the turn before sent.
pub mod prefix;
/// The post-processing modes.
pub mod processing;

use std::collections::BTreeMap;

use serde_json::Value;

use super::message::{Message, Role};
use super::settings::{Bias, Effort, Settings, Verbosity};
use crate::prompt::build::tools::stored::Invocation;
use crate::prompt::tokens::TokenCounter;
use crate::provider::backend;
use crate::store::presets::chat_completion::Preset;

/// Everything one request is made from.
pub struct Outgoing<'a> {
    /// The model the request asks, as OpenRouter names it.
    pub model: &'a str,
    /// The built prompt.
    pub messages: &'a [Message],
    /// The preset, for its samplers and its reply length.
    pub preset: &'a Preset,
    pub settings: &'a Settings,
    /// The counter whose tokenizer turns the logit bias's texts into token
    /// ids.
    pub counter: &'a TokenCounter,
}

/// The request, before post-processing.
pub fn request(outgoing: &Outgoing<'_>) -> backend::Request {
    let Outgoing {
        model,
        messages,
        preset,
        settings,
        counter,
    } = outgoing;
    let wire = messages.iter().map(wire).collect();
    let mut request = backend::Request::new(*model, wire);
    request.sampling = backend::Sampling {
        temperature: Some(preset.temperature),
        top_p: Some(preset.top_p),
        top_k: u32::try_from(preset.top_k).ok(),
        min_p: Some(preset.min_p),
        top_a: Some(preset.top_a),
        repetition_penalty: Some(preset.repetition_penalty),
        frequency_penalty: Some(preset.frequency_penalty),
        presence_penalty: Some(preset.presence_penalty),
        max_tokens: u32::try_from(preset.openai_max_tokens).ok(),
        seed: u64::try_from(settings.seed).ok(),
        stop: Vec::new(),
    };
    request.reasoning = Some(backend::Reasoning {
        include: settings.show_thoughts,
        effort: effort(settings.reasoning_effort, settings.show_thoughts),
    });
    request.verbosity = verbosity(settings.verbosity);
    request.web_search = settings.enable_web_search;
    request.middle_out = settings.middle_out;
    request.logit_bias = logit_bias(&settings.logit_bias, model, counter);
    request
}

fn wire(message: &Message) -> backend::Message {
    backend::Message {
        role: match message.role {
            Role::System => backend::Role::System,
            Role::User => backend::Role::User,
            Role::Assistant => backend::Role::Assistant,
            Role::Tool => backend::Role::Tool,
        },
        content: message.text.clone(),
        name: message.name.clone(),
        media: Vec::new(),
        tool_calls: message.calls.iter().map(Invocation::call).collect(),
        tool_call_id: message.call_id.clone(),
    }
}

/// `getReasoningEffort` for OpenRouter: `min` asks for no reasoning at all
/// when none is shown and for little otherwise, and `max` is OpenRouter's
/// `high`.
fn effort(effort: Effort, shown: bool) -> Option<backend::Effort> {
    match effort {
        Effort::Auto => None,
        Effort::Min if !shown => Some(backend::Effort::None),
        Effort::Min | Effort::Low => Some(backend::Effort::Low),
        Effort::Medium => Some(backend::Effort::Medium),
        Effort::High | Effort::Max => Some(backend::Effort::High),
    }
}

fn verbosity(verbosity: Verbosity) -> Option<backend::Verbosity> {
    match verbosity {
        Verbosity::Auto => None,
        Verbosity::Low => Some(backend::Verbosity::Low),
        Verbosity::Medium => Some(backend::Verbosity::Medium),
        Verbosity::High => Some(backend::Verbosity::High),
    }
}

/// `/api/backends/chat-completions/bias`: every token of each entry's text
/// takes the entry's value, a later entry winning a token two share. A text
/// that is a JSON list of numbers names the token ids itself. A model taverne
/// has no tokenizer for takes only those lists, because an estimated count
/// has no ids to bias.
fn logit_bias(entries: &[Bias], model: &str, counter: &TokenCounter) -> BTreeMap<u32, f64> {
    let mut out = BTreeMap::new();
    for entry in entries {
        if entry.text.is_empty() {
            continue;
        }
        let ids = raw_ids(&entry.text).or_else(|| counter.token_ids(model, &entry.text));
        for id in ids.unwrap_or_default() {
            out.insert(id, entry.value);
        }
    }
    out
}

fn raw_ids(text: &str) -> Option<Vec<u32>> {
    let trimmed = text.trim();
    if !trimmed.starts_with('[') || !trimmed.ends_with(']') {
        return None;
    }
    let Ok(Value::Array(items)) = serde_json::from_str(trimmed) else {
        return None;
    };
    items
        .iter()
        .map(|item| item.as_u64().and_then(|id| u32::try_from(id).ok()))
        .collect()
}
