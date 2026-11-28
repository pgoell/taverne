use std::collections::VecDeque;
use std::pin::Pin;

use futures_util::{Stream, StreamExt};
use serde_json::Value;

use crate::provider::backend::{Event, Finish};
use crate::provider::error::ProviderError;
use crate::provider::key::Key;
use crate::provider::openrouter::sse::{Line, Lines};

type Body = Pin<Box<dyn Stream<Item = Result<Vec<u8>, reqwest::Error>> + Send>>;

/// Turns the body of a streamed reply into events. Dropping the stream drops
/// the body with it, which stops the request.
pub(crate) fn events(
    body: impl Stream<Item = Result<Vec<u8>, reqwest::Error>> + Send + 'static,
    model: String,
    key: Key,
) -> impl Stream<Item = Result<Event, ProviderError>> + Send {
    let reply = Reply {
        body: Box::pin(body),
        lines: Lines::new(),
        ready: VecDeque::new(),
        model,
        key,
        done: false,
    };
    futures_util::stream::unfold(reply, |mut reply| async move {
        let event = reply.pop().await?;
        Some((event, reply))
    })
}

struct Reply {
    body: Body,
    lines: Lines,
    ready: VecDeque<Event>,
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
        if let Some(text) = text(&choice["delta"]["reasoning"]) {
            self.ready.push_back(Event::Reasoning(text));
        }
        if let Some(text) = text(&choice["delta"]["content"]) {
            self.ready.push_back(Event::Text(text));
        }
        if let Some(reason) = choice["finish_reason"].as_str() {
            self.ready.push_back(Event::Finish(finish(reason)));
        }
        Ok(())
    }
}

fn text(delta: &Value) -> Option<String> {
    delta
        .as_str()
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn finish(reason: &str) -> Finish {
    match reason {
        "stop" => Finish::Stop,
        "length" => Finish::Length,
        "content_filter" => Finish::Refused,
        other => Finish::Other(other.to_owned()),
    }
}
