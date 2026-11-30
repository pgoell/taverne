/// The services a translation is asked of: Google's keyless endpoint,
/// LibreTranslate and DeepL.
pub mod backend;
/// What `settings.json` holds under `extension_settings.translate`.
pub mod settings;

/// Where SillyTavern's translation extension keeps a message's translation,
/// which it shows in place of the message's own text
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/translate/index.js>).
pub const DISPLAY_TEXT: &str = "display_text";

/// Where it keeps the translation of a message's reasoning.
pub const REASONING_DISPLAY_TEXT: &str = "reasoning_display_text";
