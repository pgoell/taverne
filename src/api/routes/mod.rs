/// The backgrounds a chat is shown on: the files, their thumbnails, and
/// uploading, renaming and deleting them.
pub mod backgrounds;
/// The characters: their cards, their pictures, and PNG import and export.
pub mod characters;
/// The chats of each card and their messages: list, search, start, read a page
/// at a time, change against a revision, export; and what one chat alone is set
/// up with.
pub mod chats;
/// The chat completion presets: the files, which one is selected, and the
/// prompts and order inside one.
pub mod presets;
/// What the model provider is reached with: the key, the model list, and the
/// vector storage with its Data Bank.
pub mod provider;
/// What `settings.json` holds for the user rather than for one chat: the
/// personas they write as, and whether messages may load media from another
/// origin.
pub mod settings;
/// The lorebooks, and what each one is linked to.
pub mod worlds;
