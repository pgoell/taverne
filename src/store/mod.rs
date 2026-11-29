/// The cards in the characters folder: listing, creating, changing, renaming
/// and deleting them, with their chats.
pub mod characters;

/// The chats of a character: listing, loading, saving with an integrity check
/// and backups, renaming, deleting and exporting them as text.
pub mod chats;

/// SillyTavern's data folder: where each kind of file lives, and how a file is
/// named and written.
pub mod data_dir;

/// The pictures of the data folder: backgrounds, the personas' pictures, and
/// the thumbnails of those and of the cards.
pub mod pictures;

/// SillyTavern's presets: the `.json` files a preset folder holds, and the
/// shape of each kind of preset.
pub mod presets;

/// SillyTavern's settings file.
pub mod settings;

/// A SQLite index over the cards and chats, for listing and searching them
/// without opening every file.
pub mod index;

/// The lorebooks of the data folder.
pub mod worlds;
