/// The chat completion provider replies come from.
pub mod chosen;
/// The provider API keys, which the frontend sets and never reads back.
pub mod keys;
/// The model list a chat can be sent to.
pub mod models;
/// OpenRouter OAuth PKCE sign-in routes.
pub mod oauth;
/// The connection profiles: a provider, model, preset and templates under one
/// name.
pub mod profiles;
/// The text completion server replies come from, and the templates its
/// prompt is built from.
pub mod text;
