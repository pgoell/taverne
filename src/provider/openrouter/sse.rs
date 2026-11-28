use crate::provider::error::ProviderError;

/// What one line of the body carries.
pub(crate) enum Line {
    /// A `data:` payload, which is one JSON chunk of the reply.
    Data(String),
    /// `data: [DONE]`, which ends the reply.
    Done,
}

/// The lines of a `text/event-stream` body, read as the bytes arrive. A line
/// can be split across two chunks of the body, and OpenRouter sends comment
/// lines to keep the connection alive.
/// <https://html.spec.whatwg.org/multipage/server-sent-events.html#event-stream-interpretation>
pub(crate) struct Lines {
    buffer: Vec<u8>,
}

impl Lines {
    pub(crate) fn new() -> Self {
        Self { buffer: Vec::new() }
    }

    pub(crate) fn push(&mut self, bytes: &[u8]) {
        self.buffer.extend_from_slice(bytes);
    }

    /// The next line the buffer holds in full. `None` asks for more bytes. A
    /// comment, a blank line and a field other than `data` are dropped.
    pub(crate) fn pop(&mut self) -> Option<Result<Line, ProviderError>> {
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
