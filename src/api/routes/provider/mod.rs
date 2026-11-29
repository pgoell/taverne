/// The Data Bank: the files chats draw on, global, per character and per
/// chat.
pub mod data_bank;
/// The built-in extensions: what each keeps in `extension_settings`.
pub mod extensions;
/// The provider API keys, which the frontend sets and never reads back.
pub mod keys;
/// The model list a chat can be sent to.
pub mod models;
/// The connection profiles: a provider, model, preset and templates under one
/// name.
pub mod profiles;
/// The vector storage settings: who embeds, and what is brought back.
pub mod vectors;
