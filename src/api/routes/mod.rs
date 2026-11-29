/// What one chat alone is set up with: the persona it is written with and the
/// lorebook it draws on.
pub mod chats;
/// The provider API key, which the frontend sets and never reads back.
pub mod keys;
/// The model list a chat can be sent to.
pub mod models;
/// The personas the user writes as.
pub mod personas;
/// The chat completion presets: the files, which one is selected, and the
/// prompts and order inside one.
pub mod presets;
/// The lorebooks, and what each one is linked to.
pub mod worlds;
