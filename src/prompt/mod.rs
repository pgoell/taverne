/// Turning a character, a persona, a chat and a preset into a prompt.
pub mod build;
/// The texts that go into the prompt at a place of their own choosing.
pub mod injection;
/// SillyTavern's `{{macro}}` engine.
pub mod macros;
/// SillyTavern's regex scripts, which rewrite what the user writes, what the
/// model answers and what goes into the prompt.
pub mod regex;
/// The templates that shape a text completion prompt.
pub mod template;
/// Token counting for the prompt budget.
pub mod tokens;
/// Lorebook entries a keyword in the chat puts in the prompt.
pub mod world_info;
