mod samplers;
mod stream;

use serde_json::json;

use taverne::provider::text::client::{Completion, Endpoint};

use crate::fake::data;

/// One endpoint of each kind: OpenRouter's own completions endpoint, and a
/// server that speaks the OpenAI shape.
pub(crate) const KINDS: [Endpoint; 2] = [Endpoint::OpenRouter, Endpoint::LlamaCpp];

pub(crate) const DONE: &str = "data: [DONE]\n\n";

pub(crate) fn ask(prompt: &str) -> Completion {
    Completion::new("mistralai/mistral-7b-instruct", prompt)
}

/// A chunk that carries text, which a completion holds outside `delta`.
pub(crate) fn said(text: &str) -> String {
    data(json!({"choices": [{"text": text}]}))
}

/// The chunk that ends a completion.
pub(crate) fn ended(text: &str) -> String {
    data(json!({"choices": [{"text": text, "finish_reason": "stop"}]}))
}
