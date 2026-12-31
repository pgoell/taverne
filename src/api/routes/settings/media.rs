use axum::extract::{Path, State};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::{Error, Failure, Json};
use crate::api::state::Shared;
use crate::store::settings::file::{MediaChoice, Settings};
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

impl From<Settled> for MediaChoice {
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
    let external = shared.settings()?.external_media();
    Ok(axum::Json(External {
        forbid: external.forbid,
        allowed: stems(&external.allowed),
        forbidden: stems(&external.forbidden),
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
        settings.set_forbid_external_media(switch.forbid);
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
        settings.set_external_media(&entity, settling.choice.into());
        Ok(())
    })?;
    shown(&shared)
}

/// Where `settings.json` keeps the look. SillyTavern has no such setting, so
/// it sits under taverne's own extension key, which SillyTavern leaves alone.
const LOOK: [&str; 3] = ["extension_settings", "taverne", "message_look"];
const SHOW_THINKING: [&str; 3] = ["extension_settings", "taverne", "show_thinking"];
const SHOW_INTERNAL_STATES: [&str; 3] = ["extension_settings", "taverne", "show_internal_states"];
const SHOW_COST: [&str; 3] = ["extension_settings", "taverne", "show_cost"];

/// How the HTML a reply draws, such as a phone or a call screen, looks.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, ToSchema, PartialEq, Eq)]
#[schema(as = media::LookKind)]
#[serde(rename_all = "snake_case")]
pub enum LookKind {
    /// Its colours and fonts follow taverne's theme; its layout stays.
    #[default]
    Theme,
    /// It looks the way the reply wrote it, as in SillyTavern.
    Written,
}

/// How replies and their metadata look, on every device.
#[derive(Debug, Deserialize, Serialize, ToSchema)]
#[schema(as = media::Look)]
#[serde(deny_unknown_fields)]
pub struct Look {
    pub look: LookKind,
    /// Whether model reasoning ("thinking") blocks appear above replies.
    pub show_thinking: bool,
    /// Whether `<internal_states>` tracker blocks appear below replies.
    pub show_internal_states: bool,
    /// Whether messages and the chat header show their USD cost.
    pub show_cost: bool,
}

/// Partial update for reply display preferences.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = media::LookChange)]
#[serde(deny_unknown_fields)]
pub struct LookChange {
    pub look: Option<LookKind>,
    pub show_thinking: Option<bool>,
    pub show_internal_states: Option<bool>,
    pub show_cost: Option<bool>,
}

fn look_of(settings: &Settings) -> Look {
    let look = match settings.at(&LOOK).and_then(serde_json::Value::as_str) {
        Some("written") => LookKind::Written,
        _ => LookKind::Theme,
    };
    let show_thinking = settings
        .at(&SHOW_THINKING)
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true);
    let show_internal_states = settings
        .at(&SHOW_INTERNAL_STATES)
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true);
    let show_cost = settings
        .at(&SHOW_COST)
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    Look {
        look,
        show_thinking,
        show_internal_states,
        show_cost,
    }
}

/// How replies drawn in HTML look and which reply metadata sections appear.
#[utoipa::path(
    get,
    path = "/media/look",
    operation_id = "showMessageLook",
    tag = "media",
    responses((status = OK, description = "The look and metadata toggles replies take.", body = Look)),
)]
async fn show_look(State(shared): State<Shared>) -> Result<axum::Json<Look>, Error> {
    Ok(axum::Json(look_of(&shared.settings()?)))
}

/// Updates how replies drawn in HTML look and which metadata sections appear.
#[utoipa::path(
    put,
    path = "/media/look",
    operation_id = "changeMessageLook",
    tag = "media",
    request_body = LookChange,
    responses(
        (status = OK, description = "The look as it now stands.", body = Look),
        (status = BAD_REQUEST, description = "No such look.", body = Failure),
    ),
)]
async fn change_look(
    State(shared): State<Shared>,
    Json(change): Json<LookChange>,
) -> Result<axum::Json<Look>, Error> {
    Settings::change::<_, Error>(shared.data(), |settings| {
        if let Some(kind) = change.look {
            let name = match kind {
                LookKind::Theme => "theme",
                LookKind::Written => "written",
            };
            settings.set(&LOOK, serde_json::Value::from(name));
        }
        if let Some(show_thinking) = change.show_thinking {
            settings.set(&SHOW_THINKING, serde_json::Value::from(show_thinking));
        }
        if let Some(show_internal_states) = change.show_internal_states {
            settings.set(
                &SHOW_INTERNAL_STATES,
                serde_json::Value::from(show_internal_states),
            );
        }
        if let Some(show_cost) = change.show_cost {
            settings.set(&SHOW_COST, serde_json::Value::from(show_cost));
        }
        Ok(())
    })?;
    Ok(axum::Json(look_of(&shared.settings()?)))
}

/// The routes over the external media policy and the look of replies.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(show, switch))
        .routes(routes!(settle))
        .routes(routes!(show_look, change_look))
}
