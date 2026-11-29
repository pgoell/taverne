use axum::extract::{Path, State};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::{Error, Failure, Json};
use crate::api::state::Shared;
use crate::store::settings::file::Settings;
use crate::store::settings::media::{self, Choice};
use crate::store::settings::tags;

/// What a card settles about external media for itself, over the switch.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, ToSchema)]
#[schema(as = media::Choice)]
#[serde(rename_all = "snake_case")]
pub enum Settled {
    /// The switch decides, as it does for every card that settles nothing.
    Global,
    /// This card's chats load external media whatever the switch says.
    Allowed,
    /// This card's chats load none whatever the switch says.
    Forbidden,
}

impl From<Settled> for Choice {
    fn from(settled: Settled) -> Self {
        match settled {
            Settled::Global => Self::Global,
            Settled::Allowed => Self::Allowed,
            Settled::Forbidden => Self::Forbidden,
        }
    }
}

/// Whether messages may load pictures, sound and video from another origin.
///
/// The cards are named by their file name without `.png`. A group that settles
/// external media for itself keeps its entry in `settings.json` and is left out
/// here.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = media::External)]
pub struct External {
    /// Whether external media is kept out of the chats of every card that does
    /// not allow it for itself.
    pub forbid: bool,
    /// The cards whose chats load external media whatever `forbid` says.
    pub allowed: Vec<String>,
    /// The cards whose chats load none whatever `forbid` says.
    pub forbidden: Vec<String>,
}

/// Which way to throw the switch.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = media::Switch)]
#[serde(deny_unknown_fields)]
pub struct Switch {
    pub forbid: bool,
}

/// What one card settles.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = media::Settling)]
#[serde(deny_unknown_fields)]
pub struct Settling {
    pub choice: Settled,
}

const CARD: &str = "The card's file name without `.png`.";

fn shown(shared: &Shared) -> Result<axum::Json<External>, Error> {
    let policy = media::policy(&shared.settings()?);
    Ok(axum::Json(External {
        forbid: policy.forbid,
        allowed: stems(&policy.allowed),
        forbidden: stems(&policy.forbidden),
    }))
}

/// The cards the entity ids name, in the order they are in. SillyTavern's
/// entity id is the card's picture, `<stem>.png`, or a group's id, which
/// carries no such ending.
fn stems(entities: &[String]) -> Vec<String> {
    entities
        .iter()
        .filter_map(|entity| entity.strip_suffix(".png"))
        .map(str::to_owned)
        .collect()
}

/// Whether messages may load media from another origin, and which cards settle
/// it for themselves.
#[utoipa::path(
    get,
    path = "/media/external",
    operation_id = "showExternalMedia",
    tag = "media",
    responses((status = OK, description = "The switch and the cards that settle it for themselves.", body = External)),
)]
async fn show(State(shared): State<Shared>) -> Result<axum::Json<External>, Error> {
    shown(&shared)
}

/// Throws the switch for every card that settles nothing of its own.
///
/// It is `power_user.forbid_external_media` of `settings.json`, so SillyTavern
/// reads the same switch.
#[utoipa::path(
    put,
    path = "/media/external",
    operation_id = "switchExternalMedia",
    tag = "media",
    request_body = Switch,
    responses((status = OK, description = "The policy as it now stands.", body = External)),
)]
async fn switch(
    State(shared): State<Shared>,
    Json(switch): Json<Switch>,
) -> Result<axum::Json<External>, Error> {
    Settings::change::<_, Error>(shared.data(), |settings| {
        media::set_forbid(settings, switch.forbid);
        Ok(())
    })?;
    shown(&shared)
}

/// Settles external media for one card, whichever way the switch is thrown.
///
/// `global` takes the card out of both of SillyTavern's override lists, so the
/// switch decides for it again. A card that was renamed or deleted keeps the
/// entry it had, as it does in SillyTavern.
#[utoipa::path(
    put,
    path = "/media/external/{card}",
    operation_id = "settleExternalMedia",
    tag = "media",
    params(("card" = String, Path, description = CARD)),
    request_body = Settling,
    responses(
        (status = OK, description = "The policy as it now stands.", body = External),
        (status = BAD_REQUEST, description = "No such choice.", body = Failure),
    ),
)]
async fn settle(
    State(shared): State<Shared>,
    Path(card): Path<String>,
    Json(settling): Json<Settling>,
) -> Result<axum::Json<External>, Error> {
    let entity = tags::character_key(&card);
    Settings::change::<_, Error>(shared.data(), |settings| {
        media::set_choice(settings, &entity, settling.choice.into());
        Ok(())
    })?;
    shown(&shared)
}

/// The routes over the external media policy.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(show, switch))
        .routes(routes!(settle))
}
