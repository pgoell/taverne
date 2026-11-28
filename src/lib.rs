/// taverne's HTTP API and the server that serves it.
pub mod api;
/// Character cards stored in PNG files.
pub mod card;
/// Chats stored as `.jsonl` files.
pub mod chat;
/// Building prompts for the model.
pub mod prompt;
/// LLM clients.
pub mod provider;
/// The folder taverne keeps its files in.
pub mod store;

/// The name of this program.
pub const NAME: &str = "taverne";
