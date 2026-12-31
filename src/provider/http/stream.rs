use std::collections::VecDeque;
use std::pin::Pin;

use futures_util::{Stream, StreamExt};
use serde_json::{Map, Value};

use crate::provider::backend::{Event, Finish, ToolCall, Usage};
use crate::provider::error::ProviderError;
use crate::provider::key::Key;

type Body = Pin<Box<dyn Stream<Item = Result<Vec<u8>, reqwest::Error>> + Send>>;

/// Reads the text one choice of a chunk carries into events. A chat completion
/// and a text completion carry it in different fields and agree on the rest of
/// the body, so this is all a caller chooses.
pub(crate) type Deltas = fn(&Value, &mut VecDeque<Event>);

/// Reads the JSON chunks of one provider's stream into events.
pub(crate) trait Reader: Send + 'static {
    /// Reads one chunk. A chunk with an `error` object never reaches it.
    fn chunk(&mut self, chunk: &Value, ready: &mut VecDeque<Event>) -> Result<(), ProviderError>;

    /// Hands out what only the end of the reply makes whole.
    fn end(&mut self, ready: &mut VecDeque<Event>);
}

/// Turns the body of a streamed reply into events. Dropping the stream drops
/// the body with it, which stops the request.
pub(crate) fn events(
    body: impl Stream<Item = Result<Vec<u8>, reqwest::Error>> + Send + 'static,
    reader: impl Reader,
    model: String,
    key: Key,
) -> impl Stream<Item = Result<Event, ProviderError>> + Send {
    let reply = Reply {
        body: Box::pin(body),
        lines: Lines::new(),
        ready: VecDeque::new(),
        reader,
        model,
        key,
        done: false,
        ended: false,
    };
    futures_util::stream::unfold(reply, |mut reply| async move {
        let event = reply.pop().await?;
        Some((event, reply))
    })
}

/// The text a delta field holds, if it holds any.
pub(crate) fn text(delta: &Value) -> Option<String> {
    delta
        .as_str()
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

struct Reply<R> {
    body: Body,
    lines: Lines,
    ready: VecDeque<Event>,
    reader: R,
    model: String,
    key: Key,
    done: bool,
    ended: bool,
}

impl<R: Reader> Reply<R> {
    async fn pop(&mut self) -> Option<Result<Event, ProviderError>> {
        loop {
            if let Some(event) = self.ready.pop_front() {
                return Some(Ok(event));
            }
            if self.done {
                if self.ended {
                    return None;
                }
                self.ended = true;
                self.reader.end(&mut self.ready);
                continue;
            }
            if let Err(error) = self.step().await {
                self.done = true;
                self.ended = true;
                return Some(Err(error));
            }
        }
    }

    /// Reads on until there are events to hand out or the reply has ended.
    async fn step(&mut self) -> Result<(), ProviderError> {
        match self.lines.pop() {
            Some(Ok(Line::Data(data))) => self.chunk(&data),
            Some(Ok(Line::Done)) => {
                self.done = true;
                Ok(())
            }
            Some(Err(error)) => Err(error),
            None => self.read().await,
        }
    }

    async fn read(&mut self) -> Result<(), ProviderError> {
        match self.body.next().await {
            Some(bytes) => {
                self.lines.push(&bytes?);
                Ok(())
            }
            None => {
                self.done = true;
                Ok(())
            }
        }
    }

    /// Reads one chunk of the reply. A failure that arrives once the reply is
    /// under way comes as an `error` object inside a chunk, from every
    /// provider taverne speaks to.
    /// <https://openrouter.ai/docs/api-reference/streaming>
    fn chunk(&mut self, data: &str) -> Result<(), ProviderError> {
        let chunk: Value = serde_json::from_str(data).map_err(|error| ProviderError::Protocol {
            detail: format!("a chunk of the reply is not JSON: {error}"),
        })?;
        if !chunk["error"].is_null() {
            return Err(ProviderError::from_api(None, data, &self.model, &self.key));
        }
        self.reader.chunk(&chunk, &mut self.ready)
    }
}

/// The chunks of a chat or text completion, which carry the reply in
/// `choices`.
pub(crate) struct Choices {
    deltas: Deltas,
    /// The tool calls so far, each as the deltas have built it up.
    calls: Vec<Value>,
}

impl Choices {
    pub(crate) fn new(deltas: Deltas) -> Self {
        Self {
            deltas,
            calls: Vec::new(),
        }
    }
}

impl Reader for Choices {
    fn chunk(&mut self, chunk: &Value, ready: &mut VecDeque<Event>) -> Result<(), ProviderError> {
        let choice = &chunk["choices"][0];
        (self.deltas)(choice, ready);
        if let Some(deltas) = choice["delta"]["tool_calls"].as_array() {
            for (position, delta) in deltas.iter().enumerate() {
                let index = delta["index"]
                    .as_u64()
                    .and_then(|index| usize::try_from(index).ok())
                    .unwrap_or(position);
                if index >= MAX_CALLS {
                    continue;
                }
                if self.calls.len() <= index {
                    self.calls.resize(index + 1, Value::Object(Map::new()));
                }
                apply(&mut self.calls[index], delta);
            }
        }
        if let Some(reason) = choice["finish_reason"].as_str() {
            ready.push_back(Event::Finish(finish(reason)));
        }
        // Groq puts the usage under `x_groq`: <https://console.groq.com/docs/openai>
        if let Some(usage) = usage(&chunk["usage"]).or_else(|| usage(&chunk["x_groq"]["usage"])) {
            ready.push_back(Event::Usage(usage));
        }
        Ok(())
    }

    fn end(&mut self, ready: &mut VecDeque<Event>) {
        if !self.calls.is_empty() {
            ready.push_back(Event::ToolCalls(self.calls.drain(..).map(call).collect()));
        }
    }
}

/// How many tool calls one reply may make, so that an index a server writes
/// cannot make the list grow without end. A delta for a call past it is
/// dropped.
pub(crate) const MAX_CALLS: usize = 128;

/// `applyToolCallDelta` of SillyTavern's `public/scripts/tool-calling.js`
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/tool-calling.js>):
/// a string adds to the string it lands on, an object merges into the object,
/// and anything else takes the place of what was there.
fn apply(target: &mut Value, delta: &Value) {
    let (Value::Object(target), Value::Object(delta)) = (target, delta) else {
        return;
    };
    for (key, value) in delta {
        match (target.get_mut(key), value) {
            (Some(Value::String(held)), Value::String(more)) => held.push_str(more),
            (Some(held @ Value::Object(_)), Value::Object(_)) => apply(held, value),
            (_, Value::Object(_)) => {
                let mut fresh = Value::Object(Map::new());
                apply(&mut fresh, value);
                target.insert(key.clone(), fresh);
            }
            _ => {
                target.insert(key.clone(), value.clone());
            }
        }
    }
}

/// A call as the deltas built it. Arguments sent as an object rather than as
/// the string the API documents are written out as JSON.
fn call(built: Value) -> ToolCall {
    let text = |field: &Value| field.as_str().unwrap_or_default().to_owned();
    let arguments = &built["function"]["arguments"];
    ToolCall {
        id: text(&built["id"]),
        name: text(&built["function"]["name"]),
        arguments: match arguments {
            Value::String(arguments) => arguments.clone(),
            Value::Null => String::new(),
            other => other.to_string(),
        },
    }
}

/// The `usage` object the last chunk carries, with the cached part of the
/// prompt under `prompt_tokens_details`, or under `prompt_cache_hit_tokens`
/// from DeepSeek, and the billed USD cost when OpenRouter reports it.
/// <https://openrouter.ai/docs/use-cases/usage-accounting>
/// <https://api-docs.deepseek.com/guides/kv_cache>
fn usage(field: &Value) -> Option<Usage> {
    field.is_object().then(|| Usage {
        prompt: field["prompt_tokens"].as_u64().unwrap_or_default(),
        cached: field["prompt_tokens_details"]["cached_tokens"]
            .as_u64()
            .or_else(|| field["prompt_cache_hit_tokens"].as_u64())
            .unwrap_or_default(),
        completion: field["completion_tokens"].as_u64().unwrap_or_default(),
        cost: usage_cost(field),
    })
}

/// USD billed for one request: OpenRouter's `cost`, plus `upstream_inference_cost`
/// when `is_byok` is true so BYOK requests report total spend rather than only the
/// platform fee.
/// <https://openrouter.ai/docs/use-cases/usage-accounting>
fn usage_cost(field: &Value) -> Option<f64> {
    let valid = |value: &Value| value.as_f64().filter(|n| n.is_finite() && *n >= 0.0);
    let direct = valid(&field["cost"]);
    if field["is_byok"].as_bool() == Some(true)
        && let Some(upstream) = valid(&field["cost_details"]["upstream_inference_cost"])
    {
        return Some(direct.unwrap_or(0.0) + upstream);
    }
    direct
}

fn finish(reason: &str) -> Finish {
    match reason {
        "stop" => Finish::Stop,
        "length" => Finish::Length,
        "content_filter" => Finish::Refused,
        other => Finish::Other(other.to_owned()),
    }
}

/// What one line of the body carries.
enum Line {
    /// A `data:` payload, which is one JSON chunk of the reply.
    Data(String),
    /// `data: [DONE]`, which ends the reply.
    Done,
}

/// The lines of a `text/event-stream` body, read as the bytes arrive. A line
/// can be split across two chunks of the body, and a server sends comment
/// lines to keep the connection alive.
/// <https://html.spec.whatwg.org/multipage/server-sent-events.html#event-stream-interpretation>
struct Lines {
    buffer: Vec<u8>,
    start: usize,
}

impl Lines {
    fn new() -> Self {
        Self {
            buffer: Vec::new(),
            start: 0,
        }
    }

    fn push(&mut self, bytes: &[u8]) {
        self.buffer.drain(..self.start);
        self.start = 0;
        self.buffer.extend_from_slice(bytes);
    }

    /// The next line the buffer holds in full. `None` asks for more bytes. A
    /// comment, a blank line and a field other than `data` are dropped.
    fn pop(&mut self) -> Option<Result<Line, ProviderError>> {
        loop {
            let rest = &self.buffer[self.start..];
            let end = rest.iter().position(|&byte| byte == b'\n')?;
            self.start += end + 1;
            let Ok(text) = str::from_utf8(&rest[..end]) else {
                return Some(Err(ProviderError::Protocol {
                    detail: "the stream is not UTF-8".to_owned(),
                }));
            };
            let Some(data) = text.trim_end().strip_prefix("data:") else {
                continue;
            };
            let data = data.trim();
            if data.is_empty() {
                continue;
            }
            return Some(Ok(if data == "[DONE]" {
                Line::Done
            } else {
                Line::Data(data.to_owned())
            }));
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn read(chunk: &Value) -> Vec<Event> {
        let mut ready = VecDeque::new();
        Choices::new(|_, _| {})
            .chunk(chunk, &mut ready)
            .expect("the chunk is read");
        ready.into()
    }

    #[test]
    fn usage_under_x_groq_counts_when_the_chunk_has_none_of_its_own() {
        let groq = json!({"usage": {"prompt_tokens": 12, "completion_tokens": 5}});
        assert_eq!(
            read(&json!({"choices": [], "x_groq": groq})),
            [Event::Usage(Usage {
                prompt: 12,
                cached: 0,
                completion: 5,
                cost: None,
            })]
        );
        let own = json!({"prompt_tokens": 7, "completion_tokens": 3});
        assert_eq!(
            read(&json!({"choices": [], "usage": own, "x_groq": groq})),
            [Event::Usage(Usage {
                prompt: 7,
                cached: 0,
                completion: 3,
                cost: None,
            })]
        );
    }

    #[test]
    fn usage_reads_direct_and_byok_costs() {
        let standard = json!({
            "choices": [],
            "usage": {"prompt_tokens": 100, "completion_tokens": 20, "cost": 0.0042}
        });
        assert_eq!(
            read(&standard),
            [Event::Usage(Usage {
                prompt: 100,
                cached: 0,
                completion: 20,
                cost: Some(0.0042),
            })]
        );

        let byok = json!({
            "choices": [],
            "usage": {
                "prompt_tokens": 100,
                "completion_tokens": 20,
                "cost": 0.0005,
                "is_byok": true,
                "cost_details": {"upstream_inference_cost": 0.01}
            }
        });
        assert_eq!(
            read(&byok),
            [Event::Usage(Usage {
                prompt: 100,
                cached: 0,
                completion: 20,
                cost: Some(0.0105),
            })]
        );
    }
}
