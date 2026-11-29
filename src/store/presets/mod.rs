/// A chat completion preset, as `OpenAI Settings` holds it.
pub mod chat_completion;

/// A folder of presets of one kind: list, read, save, rename and delete.
pub mod folder;

/// A system prompt, as `sysprompt/` holds it.
pub mod sysprompt;

/// A text completion preset, as `TextGen Settings` holds it.
pub mod text_completion;

/// The chat completion preset SillyTavern ships, which the first run selects.
pub mod default;
