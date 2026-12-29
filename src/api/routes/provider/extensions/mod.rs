use utoipa_axum::router::OpenApiRouter;

use crate::api::state::Shared;

/// The assistant: a conversation with the chat's model that reads the app and
/// proposes changes.
pub mod assistant;
/// Captioning: what an uploaded picture holds, for a model that cannot see it.
pub mod caption;
/// Character expressions: the sprites, the settings, and classifying a
/// message.
pub mod expressions;
/// Image generation: the settings, the models that draw, and drawing a
/// picture into a chat.
pub mod sd;
/// Speech: which voice reads a message aloud and how the text is shaped
/// first, kept where SillyTavern's `tts` extension keeps it.
pub mod speech;
/// Translating a message, and the user's own text, with Google,
/// LibreTranslate or DeepL.
pub mod translate;

/// Every route of SillyTavern's built-in extensions.
pub fn routes(max_upload: Option<usize>) -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .merge(assistant::routes(max_upload))
        .merge(caption::routes())
        .merge(expressions::routes(max_upload))
        .merge(sd::routes())
        .merge(speech::routes())
        .merge(translate::routes())
}
