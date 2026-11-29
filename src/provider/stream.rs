use std::collections::VecDeque;
use std::pin::Pin;

use futures_util::{Stream, StreamExt};
use serde_json::Value;

use crate::provider::backend::{Event, Finish, Usage};
use crate::provider::error::ProviderError;
use crate::provider::key::Key;

type Body = Pin<Box<dyn Stream<Item = Result<Vec<u8>, reqwest::Error>> + Send>>;

/// Reads the text one choice of a chunk carries into events. A chat completion
/// and a text completion carry it in different fields and agree on the rest of
/// the body, so this is all a caller chooses.
pub(crate) type Deltas = fn(&Value, &mut VecDeque<Event>);

/// Turns the body of a streamed reply into events. Dropping the stream drops
/// the body with it, which stops the request.
pub(crate) fn events(
    body: impl Stream<Item = Result<Vec<u8>, reqwest::Error>> + Send + 'static,
    deltas: Deltas,
    model: String,
    key: Key,
) -> impl Stream<Item = Result<Event, ProviderError>> + Send {
    let reply = Reply {
        body: Box::pin(body),
        lines: Lines::new(),
        ready: VecDeque::new(),
        deltas,
        model,
        key,
        done: false,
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

struct Reply {
    body: Body,
    lines: Lines,
    ready: VecDeque<Event>,
    deltas: Deltas,
    model: String,
    key: Key,
    done: bool,
}

impl Reply {
    async fn pop(&mut self) -> Option<Result<Event, ProviderError>> {
        loop {
            if let Some(event) = self.ready.pop_front() {
                return Some(Ok(event));
            }
            if self.done {
                return None;
            }
            if let Err(error) = self.step().await {
                self.done = true;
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
    /// under way comes as an `error` object inside a chunk.
    /// <https://openrouter.ai/docs/api-reference/streaming>
    fn chunk(&mut self, data: &str) -> Result<(), ProviderError> {
        let chunk: Value = serde_json::from_str(data).map_err(|error| ProviderError::Protocol {
            detail: format!("a chunk of the reply is not JSON: {error}"),
        })?;
        if !chunk["error"].is_null() {
            return Err(ProviderError::from_api(None, data, &self.model, &self.key));
        }
        let choice = &chunk["choices"][0];
        (self.deltas)(choice, &mut self.ready);
        if let Some(reason) = choice["finish_reason"].as_str() {
            self.ready.push_back(Event::Finish(finish(reason)));
        }
        if let Some(usage) = usage(&chunk["usage"]) {
            self.ready.push_back(Event::Usage(usage));
        }
        Ok(())
    }
}

/// The `usage` object the last chunk carries, with the cached part of the
/// prompt under `prompt_tokens_details`.
/// <https://openrouter.ai/docs/use-cases/usage-accounting>
fn usage(field: &Value) -> Option<Usage> {
    field.is_object().then(|| Usage {
        prompt: field["prompt_tokens"].as_u64().unwrap_or_default(),
        cached: field["prompt_tokens_details"]["cached_tokens"]
            .as_u64()
            .unwrap_or_default(),
        completion: field["completion_tokens"].as_u64().unwrap_or_default(),
    })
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
}

impl Lines {
    fn new() -> Self {
        Self { buffer: Vec::new() }
    }

    fn push(&mut self, bytes: &[u8]) {
        self.buffer.extend_from_slice(bytes);
    }

    /// The next line the buffer holds in full. `None` asks for more bytes. A
    /// comment, a blank line and a field other than `data` are dropped.
    fn pop(&mut self) -> Option<Result<Line, ProviderError>> {
        loop {
            let end = self.buffer.iter().position(|&byte| byte == b'\n')?;
            let line: Vec<u8> = self.buffer.drain(..=end).collect();
            let Ok(text) = str::from_utf8(&line[..end]) else {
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
