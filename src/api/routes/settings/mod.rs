use utoipa_axum::router::OpenApiRouter;

use crate::api::state::Shared;

mod media;
mod personas;

/// Every route over what `settings.json` holds for the user rather than for one
/// chat: the personas they write as, and whether messages may load pictures,
/// sound and video from another origin.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .merge(media::routes())
        .merge(personas::routes())
}
