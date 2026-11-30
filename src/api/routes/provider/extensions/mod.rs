use utoipa_axum::router::OpenApiRouter;

use crate::api::state::Shared;

/// Speech: which voice reads a message aloud and how the text is shaped
/// first, kept where SillyTavern's `tts` extension keeps it.
pub mod speech;
/// Translating a message, and the user's own text, with Google,
/// LibreTranslate or DeepL.
pub mod translate;

/// Every route of SillyTavern's built-in extensions.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .merge(speech::routes())
        .merge(translate::routes())
}
