/// taverne's HTTP API and the server that serves it.
pub mod api;
/// The file formats SillyTavern stores: character cards and chats.
pub mod format;
/// Building prompts for the model.
pub mod prompt;
/// LLM clients.
pub mod provider;
/// SillyTavern's slash command language, STscript.
pub mod script;
/// The folder taverne keeps its files in.
pub mod store;

/// The name of this program.
pub const NAME: &str = "taverne";
