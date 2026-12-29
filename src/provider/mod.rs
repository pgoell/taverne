/// The interface every chat provider answers to.
pub mod backend;
/// The chat providers: OpenRouter, Claude, Gemini and the OpenAI-style APIs.
pub mod chat;
/// What went wrong talking to a provider.
pub mod error;
/// Shared outbound HTTP client, SSRF guard and SSE stream reader.
pub mod http;
/// An API key that no log line or error message can leak.
pub mod key;
/// Text completions, from OpenRouter and from OpenAI-style servers.
pub mod text;
