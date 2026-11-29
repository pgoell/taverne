/// SillyTavern's `settings.json`, read and written key by key.
pub mod file;

/// Whether messages may load pictures, sound and video from another origin,
/// globally and per character or group.
pub mod media;

/// The personas the user writes as, as the settings hold them.
pub mod personas;

/// The connection profiles: a provider, model, preset and templates under one
/// name, switched to at once.
pub mod profiles;

/// SillyTavern's `secrets.json`, which keeps the provider API keys.
pub mod secrets;

/// The tags of the character list, which character or group carries which,
/// and which tags are folders.
pub mod tags;
