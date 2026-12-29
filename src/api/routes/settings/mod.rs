use utoipa_axum::router::OpenApiRouter;

use crate::api::state::Shared;

mod caching;
mod display;
mod media;
mod personas;

/// Every route over what `settings.json` holds for the user rather than for one
/// chat: the personas they write as, whether messages may load pictures,
/// sound and video from another origin, and the regex scripts that change how
/// messages are shown.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .merge(caching::routes())
        .merge(display::routes())
        .merge(media::routes())
        .merge(personas::routes())
}
