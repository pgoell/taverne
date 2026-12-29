use utoipa_axum::router::OpenApiRouter;

use crate::api::state::Shared;

mod caching;
mod display;
mod media;
mod personas;
mod workspace;

/// Every route over what `settings.json` holds for the user rather than for one
/// chat: the personas they write as, whether messages may load pictures,
/// sound and video from another origin, the regex scripts that change how
/// messages are shown, and full workspace archive export and import.
pub fn routes(max_upload: Option<usize>) -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .merge(caching::routes())
        .merge(display::routes())
        .merge(media::routes())
        .merge(personas::routes(max_upload))
        .merge(workspace::routes(max_upload))
}
