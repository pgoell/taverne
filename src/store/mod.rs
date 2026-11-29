/// The cards in the characters folder: listing, creating, changing, renaming
/// and deleting them, with their chats.
pub mod characters;
/// SillyTavern's data folder: where each kind of file lives, and how a file is
/// named and written.
pub mod data_dir;

/// The personas the user writes as, as the settings hold them.
pub mod personas;

/// SillyTavern's presets: the `.json` files a preset folder holds, and the
/// shape of each kind of preset.
pub mod presets;

/// SillyTavern's settings file.
pub mod settings;

/// The lorebooks of the data folder.
pub mod worlds;
