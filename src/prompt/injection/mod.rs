/// The author's note: its settings in a chat and its defaults in the settings.
pub mod note;
/// The extension prompts a turn raises, and the chat they go into.
pub mod prompts;
/// What the prompts are read from, and the pass that raises them.
pub mod sources;
/// The running summary of a chat: when a new one is due, and how it goes into
/// the prompt.
pub mod summary;
/// Retrieval by meaning: old messages, the Data Bank's chunks and lorebook
/// entries brought into the prompt from the vector storage.
pub mod vectors;
