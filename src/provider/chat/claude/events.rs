//! The events of a streamed Messages API reply.
//! <https://docs.claude.com/en/docs/build-with-claude/streaming>

use std::collections::VecDeque;

use serde_json::Value;

use crate::provider::backend::{Event, Finish, ToolCall, Usage};
use crate::provider::error::ProviderError;
use crate::provider::http::stream::{MAX_CALLS, Reader};

/// What the blocks of the reply have built so far.
pub(super) struct Blocks {
    /// Whether the model's thinking goes out as reasoning.
    show_thinking: bool,
    /// The tool calls, each by the index of the block it came in.
    calls: Vec<(u64, ToolCall)>,
    usage: Usage,
}

impl Blocks {
    pub(super) fn new(show_thinking: bool) -> Self {
        Self {
            show_thinking,
            calls: Vec::new(),
            usage: Usage::default(),
        }
    }

    /// The input tokens, which the API counts apart from the cached ones it
    /// read and wrote.
    fn input(&mut self, usage: &Value) {
        let count = |field: &str| usage[field].as_u64();
        if let Some(input) = count("input_tokens") {
            let read = count("cache_read_input_tokens").unwrap_or_default();
            let written = count("cache_creation_input_tokens").unwrap_or_default();
            self.usage.prompt = input + read + written;
            self.usage.cached = read;
        }
        if let Some(output) = count("output_tokens") {
            self.usage.completion = output;
        }
    }
}

impl Reader for Blocks {
    fn chunk(&mut self, chunk: &Value, ready: &mut VecDeque<Event>) -> Result<(), ProviderError> {
        match chunk["type"].as_str().unwrap_or_default() {
            "message_start" => self.input(&chunk["message"]["usage"]),
            "content_block_start" => {
                let block = &chunk["content_block"];
                if block["type"] == "tool_use" && self.calls.len() < MAX_CALLS {
                    let text = |field: &str| block[field].as_str().unwrap_or_default().to_owned();
                    self.calls.push((
                        chunk["index"].as_u64().unwrap_or_default(),
                        ToolCall {
                            id: text("id"),
                            name: text("name"),
                            arguments: String::new(),
                        },
                    ));
                }
            }
            "content_block_delta" => {
                let delta = &chunk["delta"];
                let text = |field: &str| {
                    delta[field]
                        .as_str()
                        .filter(|text| !text.is_empty())
                        .map(str::to_owned)
                };
                match delta["type"].as_str().unwrap_or_default() {
                    "text_delta" => {
                        if let Some(text) = text("text") {
                            ready.push_back(Event::Text(text));
                        }
                    }
                    "thinking_delta" if self.show_thinking => {
                        if let Some(text) = text("thinking") {
                            ready.push_back(Event::Reasoning(text));
                        }
                    }
                    "input_json_delta" => {
                        let index = chunk["index"].as_u64();
                        if let Some((_, call)) =
                            self.calls.iter_mut().find(|(at, _)| Some(*at) == index)
                        {
                            call.arguments
                                .push_str(delta["partial_json"].as_str().unwrap_or_default());
                        }
                    }
                    _ => {}
                }
            }
            "message_delta" => {
                self.input(&chunk["usage"]);
                if let Some(reason) = chunk["delta"]["stop_reason"].as_str() {
                    ready.push_back(Event::Finish(finish(reason)));
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn end(&mut self, ready: &mut VecDeque<Event>) {
        if !self.calls.is_empty() {
            let calls = self
                .calls
                .drain(..)
                .map(|(_, mut call)| {
                    if call.arguments.is_empty() {
                        call.arguments = "{}".to_owned();
                    }
                    call
                })
                .collect();
            ready.push_back(Event::ToolCalls(calls));
        }
        if self.usage != Usage::default() {
            ready.push_back(Event::Usage(self.usage));
        }
    }
}

/// <https://docs.claude.com/en/api/handling-stop-reasons>
fn finish(reason: &str) -> Finish {
    match reason {
        "end_turn" | "stop_sequence" => Finish::Stop,
        "max_tokens" | "model_context_window_exceeded" => Finish::Length,
        "refusal" => Finish::Refused,
        other => Finish::Other(other.to_owned()),
    }
}
