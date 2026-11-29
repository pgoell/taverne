//! Follows SillyTavern 1.19.0's `public/scripts/reasoning.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/reasoning.js>)
//! and the templates of `default/content/presets/reasoning/`.

/// Earlier reasoning put back into the chat a prompt is built from.
pub mod history;
/// Marked reasoning split out of a reply as it streams.
pub mod split;
/// The keys a message keeps its reasoning under.
pub mod stored;
/// The reasoning template and the settings around it.
pub mod template;
