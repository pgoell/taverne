/// Reading every file of a data folder, to see what the code makes of a real
/// SillyTavern folder.
pub mod check;
/// SillyTavern's data folder: where each kind of file lives, and how a file is
/// named and written.
pub mod data_dir;

/// SillyTavern's presets: the `.json` files a preset folder holds, and the
/// shape of each kind of preset.
pub mod presets;

/// The lorebooks of the data folder.
pub mod worlds;
