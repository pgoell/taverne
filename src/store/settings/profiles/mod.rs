/// Applying a profile to the settings, and saving the settings' connection as
/// one.
pub mod connection;

/// The connection profiles the settings hold.
pub mod profile;

/// The chat completion provider the settings connect to, and its model.
pub mod source;

/// Where a profile's provider points the settings, SillyTavern's
/// `CONNECT_API_MAP`.
pub mod target;
