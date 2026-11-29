use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::{Code, Error, Failure, Json};
use crate::api::state::Shared;
use crate::store::characters::Characters;
use crate::store::settings::file::Settings;
use crate::store::worlds::{self, Worlds};

/// Every lorebook of the `worlds` folder, and the ones picked for every chat.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = worlds::Listed)]
pub struct Listed {
    pub names: Vec<String>,
    /// The names in `world_info.globalSelect`, whether or not a file of each
    /// name is there.
    pub global: Vec<String>,
}

/// Which lorebooks every chat draws on.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = worlds::Global)]
pub struct Global {
    pub names: Vec<String>,
}

/// Which lorebook something is linked to.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = worlds::Linked)]
pub struct Linked {
    /// The name of a lorebook, or nothing to leave it linked to none.
    #[serde(default)]
    pub name: Option<String>,
}

/// Every lorebook, and the lorebooks every chat draws on.
#[utoipa::path(
    get,
    path = "/worlds",
    operation_id = "listWorlds",
    tag = "worlds",
    responses((status = OK, description = "The lorebooks.", body = Listed)),
)]
async fn list(State(shared): State<Shared>) -> Result<axum::Json<Listed>, Error> {
    Ok(axum::Json(Listed {
        names: Worlds::new(shared.data()).names()?,
        global: worlds::global(&shared.settings()?),
    }))
}

/// One lorebook, as its file holds it.
///
/// Every key of the file comes back, so that a client can send it back
/// unchanged, entries taverne knows nothing about included.
#[utoipa::path(
    get,
    path = "/worlds/{name}",
    operation_id = "readWorld",
    tag = "worlds",
    params(("name" = String, Path, description = "The lorebook's name.")),
    responses(
        (status = OK, description = "The lorebook's keys.", body = HashMap<String, Value>),
        (status = NOT_FOUND, description = "No lorebook of that name.", body = Failure),
    ),
)]
async fn read(
    State(shared): State<Shared>,
    Path(name): Path<String>,
) -> Result<axum::Json<Value>, Error> {
    Ok(axum::Json(Worlds::new(shared.data()).stored(&name)?))
}

/// Writes a lorebook, over a lorebook of that name if there is one.
///
/// The body is a world file: an object whose `entries` is an object of
/// entries, one key per entry, as SillyTavern writes them. A body of another
/// shape is refused rather than written, because SillyTavern reads such a file
/// as a lorebook with no entries at all.
#[utoipa::path(
    put,
    path = "/worlds/{name}",
    operation_id = "saveWorld",
    tag = "worlds",
    params(("name" = String, Path, description = "The lorebook's name.")),
    request_body = HashMap<String, Value>,
    responses(
        (status = NO_CONTENT, description = "The lorebook is written."),
        (status = BAD_REQUEST, description = "The body is no world file.", body = Failure),
    ),
)]
async fn save(
    State(shared): State<Shared>,
    Path(name): Path<String>,
    Json(body): Json<Value>,
) -> Result<StatusCode, Error> {
    if !body["entries"].is_object() {
        return Err(Error::new(
            Code::BadRequest,
            "a lorebook is a JSON object whose \"entries\" is an object of its entries",
        ));
    }
    Worlds::new(shared.data()).save(&name, &body)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Picks the lorebooks every chat draws on, `world_info.globalSelect`.
#[utoipa::path(
    put,
    path = "/worlds/global",
    operation_id = "pickGlobalWorlds",
    tag = "worlds",
    request_body = Global,
    responses((status = NO_CONTENT, description = "The lorebooks are picked.")),
)]
async fn pick_global(
    State(shared): State<Shared>,
    Json(global): Json<Global>,
) -> Result<StatusCode, Error> {
    Settings::change::<_, Error>(shared.data(), |settings| {
        worlds::set_global(settings, &global.names);
        Ok(())
    })?;
    Ok(StatusCode::NO_CONTENT)
}

/// Links a lorebook to a card, as the card's `extensions.world`.
///
/// Every chat with that character draws on the lorebook. The card keeps every
/// other field, and a name no file has is written as SillyTavern writes it and
/// left out of the prompt.
#[utoipa::path(
    put,
    path = "/characters/{card}/world",
    operation_id = "linkCharacterWorld",
    tag = "worlds",
    params(("card" = String, Path, description = "The card's file name without `.png`.")),
    request_body = Linked,
    responses(
        (status = NO_CONTENT, description = "The card is linked."),
        (status = NOT_FOUND, description = "No card of that name.", body = Failure),
    ),
)]
async fn link_card(
    State(shared): State<Shared>,
    Path(card): Path<String>,
    Json(linked): Json<Linked>,
) -> Result<StatusCode, Error> {
    let characters = Characters::new(shared.data().clone());
    let mut found = characters.read(&card)?;
    found.card.extensions.world = linked.name.unwrap_or_default();
    characters.edit(&card, &found.card)?;
    Ok(StatusCode::NO_CONTENT)
}

/// The routes over the lorebooks, and over what each one is linked to.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(list))
        .routes(routes!(pick_global))
        .routes(routes!(read, save))
        .routes(routes!(link_card))
}
