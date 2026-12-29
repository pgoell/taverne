/// Where a request marks the prefix the provider should cache.
pub mod cache;
/// The client for OpenRouter's chat completions API.
pub mod client;
/// Embeddings, from OpenRouter or any OpenAI-style server.
pub mod embeddings;
/// Pictures from a model whose output modalities include `image`.
pub mod images;
/// The model list OpenRouter offers.
pub mod models;
/// OpenRouter OAuth PKCE session storage and code exchange.
pub mod oauth;
