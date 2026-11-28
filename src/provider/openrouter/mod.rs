/// The client for OpenRouter's chat completions API.
pub mod client;
/// The model list OpenRouter offers.
pub mod models;
/// The `text/event-stream` lines of a streamed reply.
pub mod sse;
/// A streamed reply, turned into events.
pub mod stream;
