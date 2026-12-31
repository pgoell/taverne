//! The chunks of a streamed Gemini reply, each a whole
//! `GenerateContentResponse`.
//! <https://ai.google.dev/api/generate-content#v1beta.GenerateContentResponse>

use std::collections::VecDeque;

use serde_json::Value;

use crate::provider::backend::{Event, Finish, ToolCall, Usage};
use crate::provider::error::ProviderError;
use crate::provider::http::stream::{MAX_CALLS, Reader};

pub(super) struct Candidate {
    show_thoughts: bool,
    calls: Vec<ToolCall>,
    usage: Option<Usage>,
}

impl Candidate {
    pub(super) fn new(show_thoughts: bool) -> Self {
        Self {
            show_thoughts,
            calls: Vec::new(),
            usage: None,
        }
    }
}

impl Reader for Candidate {
    fn chunk(&mut self, chunk: &Value, ready: &mut VecDeque<Event>) -> Result<(), ProviderError> {
        if let Some(reason) = chunk["promptFeedback"]["blockReason"].as_str() {
            return Err(ProviderError::Refused {
                reasons: vec![reason.to_owned()],
            });
        }
        let candidate = &chunk["candidates"][0];
        for part in candidate["content"]["parts"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
        {
            if let Some(text) = part["text"].as_str().filter(|text| !text.is_empty()) {
                if part["thought"].as_bool().unwrap_or(false) {
                    if self.show_thoughts {
                        ready.push_back(Event::Reasoning(text.to_owned()));
                    }
                } else {
                    ready.push_back(Event::Text(text.to_owned()));
                }
            }
            let call = &part["functionCall"];
            if call.is_object() && self.calls.len() < MAX_CALLS {
                let id = call["id"]
                    .as_str()
                    .map_or_else(|| format!("call_{}", self.calls.len()), str::to_owned);
                self.calls.push(ToolCall {
                    id,
                    name: call["name"].as_str().unwrap_or_default().to_owned(),
                    arguments: if call["args"].is_null() {
                        "{}".to_owned()
                    } else {
                        call["args"].to_string()
                    },
                });
            }
        }
        if let Some(reason) = candidate["finishReason"].as_str() {
            ready.push_back(Event::Finish(finish(reason)));
        }
        let usage = &chunk["usageMetadata"];
        if usage.is_object() {
            let count = |field: &str| usage[field].as_u64().unwrap_or_default();
            self.usage = Some(Usage {
                prompt: count("promptTokenCount"),
                cached: count("cachedContentTokenCount"),
                completion: count("candidatesTokenCount") + count("thoughtsTokenCount"),
                cost: None,
            });
        }
        Ok(())
    }

    fn end(&mut self, ready: &mut VecDeque<Event>) {
        if !self.calls.is_empty() {
            ready.push_back(Event::ToolCalls(std::mem::take(&mut self.calls)));
        }
        if let Some(usage) = self.usage.take() {
            ready.push_back(Event::Usage(usage));
        }
    }
}

/// <https://ai.google.dev/api/generate-content#FinishReason>
fn finish(reason: &str) -> Finish {
    match reason {
        "STOP" => Finish::Stop,
        "MAX_TOKENS" => Finish::Length,
        "SAFETY" | "RECITATION" | "BLOCKLIST" | "PROHIBITED_CONTENT" | "SPII" => Finish::Refused,
        other => Finish::Other(other.to_lowercase()),
    }
}
