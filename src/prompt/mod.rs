/// The builders that turn a chat into the prompt a model takes.
pub mod build;
/// The texts that go into the prompt at a place of their own choosing.
pub mod injection;
/// SillyTavern's `{{macro}}` engine.
pub mod macros;
/// The templates that shape a text completion prompt.
pub mod template;
/// Token counting for the prompt budget.
pub mod tokens;
/// Lorebook entries a keyword in the chat puts in the prompt.
pub mod world_info;
