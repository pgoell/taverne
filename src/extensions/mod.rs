/// Captioning: what an uploaded picture holds, for a model that cannot see it.
pub mod caption;
/// Character expressions: the labels, the classification prompt and what a
/// classifier's answer means.
pub mod expressions;
/// SillyTavern's slash command language, STscript, which its Quick Replies run.
pub mod script;
/// Image generation: the prompt modes, their templates and the prefixes a
/// picture is drawn with.
pub mod sd;
/// Translating a message and the user's own text, with Google,
/// LibreTranslate or DeepL.
pub mod translate;
