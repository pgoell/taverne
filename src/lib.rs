/// taverne's HTTP API and the server that serves it.
pub mod api;
/// What SillyTavern's built-in extensions do, where it is neither a store nor
/// a provider call.
pub mod extensions;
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
