use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::{Code, Error, Failure, Json};
use crate::api::state::Shared;
use crate::prompt::world_info::activation::Strategy;
use crate::store::characters::Characters;
use crate::store::settings::file::Settings;
use crate::store::worlds::{self, WorldInfoSettings, Worlds};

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

/// A new name for a lorebook.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = worlds::Renamed)]
pub struct Renamed {
    pub name: String,
}

/// The sanitized name a renamed lorebook landed under.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = worlds::Named)]
pub struct Named {
    pub name: String,
}

/// Extra lorebooks linked to one character (`charLore`).
#[derive(Debug, Deserialize, Serialize, ToSchema)]
#[schema(as = worlds::CharacterBooks)]
pub struct CharacterBooks {
    pub names: Vec<String>,
}

/// Global World Info scan, budget, and ordering settings.
#[derive(Debug, Deserialize, Serialize, ToSchema)]
#[schema(as = worlds::Settings)]
pub struct GlobalSettings {
    pub scan_depth: usize,
    pub budget_percent: usize,
    pub budget_cap: usize,
    pub include_names: bool,
    pub recursive: bool,
    pub max_recursion_steps: usize,
    pub min_activations: usize,
    pub min_activations_depth_max: usize,
    pub case_sensitive: bool,
    pub match_whole_words: bool,
    pub use_group_scoring: bool,
    /// `0` evenly, `1` character first, `2` global first.
    pub character_strategy: u64,
}

impl From<WorldInfoSettings> for GlobalSettings {
    fn from(stored: WorldInfoSettings) -> Self {
        Self {
            scan_depth: stored.scan_depth,
            budget_percent: stored.budget_percent,
            budget_cap: stored.budget_cap,
            include_names: stored.include_names,
            recursive: stored.recursive,
            max_recursion_steps: stored.max_recursion_steps,
            min_activations: stored.min_activations,
            min_activations_depth_max: stored.min_activations_depth_max,
            case_sensitive: stored.case_sensitive,
            match_whole_words: stored.match_whole_words,
            use_group_scoring: stored.use_group_scoring,
            character_strategy: stored.strategy.number(),
        }
    }
}

impl From<GlobalSettings> for WorldInfoSettings {
    fn from(sent: GlobalSettings) -> Self {
        Self {
            scan_depth: sent.scan_depth,
            budget_percent: sent.budget_percent,
            budget_cap: sent.budget_cap,
            include_names: sent.include_names,
            recursive: sent.recursive,
            max_recursion_steps: sent.max_recursion_steps,
            min_activations: sent.min_activations,
            min_activations_depth_max: sent.min_activations_depth_max,
            case_sensitive: sent.case_sensitive,
            match_whole_words: sent.match_whole_words,
            use_group_scoring: sent.use_group_scoring,
            strategy: Strategy::of(sent.character_strategy),
        }
    }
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

/// Deletes a lorebook and cleans up references in global selection, `charLore`,
/// and persona lorebooks.
#[utoipa::path(
    delete,
    path = "/worlds/{name}",
    operation_id = "deleteWorld",
    tag = "worlds",
    params(("name" = String, Path, description = "The lorebook's name.")),
    responses(
        (status = NO_CONTENT, description = "The lorebook is deleted."),
        (status = NOT_FOUND, description = "No lorebook of that name.", body = Failure),
    ),
)]
async fn delete(
    State(shared): State<Shared>,
    Path(name): Path<String>,
) -> Result<StatusCode, Error> {
    let worlds = Worlds::new(shared.data());
    let stored = worlds.file_name(&name)?;
    worlds.delete(&stored)?;
    Settings::change::<_, Error>(shared.data(), |settings| {
        worlds::rename_references(settings, &stored, None);
        Ok(())
    })?;
    Ok(StatusCode::NO_CONTENT)
}

/// Renames a lorebook and updates references in global selection, `charLore`,
/// and persona lorebooks.
#[utoipa::path(
    post,
    path = "/worlds/{name}/rename",
    operation_id = "renameWorld",
    tag = "worlds",
    params(("name" = String, Path, description = "The lorebook's current name.")),
    request_body = Renamed,
    responses(
        (status = OK, description = "The lorebook's new name.", body = Named),
        (status = BAD_REQUEST, description = "No file can be named that.", body = Failure),
        (status = NOT_FOUND, description = "No lorebook of that name.", body = Failure),
        (status = CONFLICT, description = "A lorebook of the new name already exists.", body = Failure),
    ),
)]
async fn rename(
    State(shared): State<Shared>,
    Path(name): Path<String>,
    Json(renamed): Json<Renamed>,
) -> Result<axum::Json<Named>, Error> {
    let worlds = Worlds::new(shared.data());
    let old = worlds.file_name(&name)?;
    let fresh = worlds.rename(&old, &renamed.name)?;
    if fresh != old {
        Settings::change::<_, Error>(shared.data(), |settings| {
            worlds::rename_references(settings, &old, Some(&fresh));
            Ok(())
        })?;
    }
    Ok(axum::Json(Named { name: fresh }))
}

/// Reads the global World Info scan, budget, and ordering settings.
#[utoipa::path(
    get,
    path = "/worlds/settings",
    operation_id = "readWorldSettings",
    tag = "worlds",
    responses((status = OK, description = "The global World Info settings.", body = GlobalSettings)),
)]
async fn read_settings(State(shared): State<Shared>) -> Result<axum::Json<GlobalSettings>, Error> {
    let stored = WorldInfoSettings::read(&shared.settings()?);
    Ok(axum::Json(GlobalSettings::from(stored)))
}

/// Updates the global World Info scan, budget, and ordering settings.
#[utoipa::path(
    put,
    path = "/worlds/settings",
    operation_id = "saveWorldSettings",
    tag = "worlds",
    request_body = GlobalSettings,
    responses((status = NO_CONTENT, description = "The settings are written.")),
)]
async fn save_settings(
    State(shared): State<Shared>,
    Json(sent): Json<GlobalSettings>,
) -> Result<StatusCode, Error> {
    let next = WorldInfoSettings::from(sent);
    Settings::change::<_, Error>(shared.data(), |settings| {
        next.write(settings);
        Ok(())
    })?;
    Ok(StatusCode::NO_CONTENT)
}

/// Reads the additional lorebooks (`charLore`) linked to a character.
#[utoipa::path(
    get,
    path = "/characters/{card}/worlds",
    operation_id = "listCharacterWorlds",
    tag = "worlds",
    params(("card" = String, Path, description = "The card's file name without `.png`.")),
    responses(
        (status = OK, description = "The character's additional lorebooks.", body = CharacterBooks),
        (status = NOT_FOUND, description = "No card of that name.", body = Failure),
    ),
)]
async fn list_card_worlds(
    State(shared): State<Shared>,
    Path(card): Path<String>,
) -> Result<axum::Json<CharacterBooks>, Error> {
    let _found = Characters::new(shared.data().clone()).read(&card)?;
    let names = worlds::extra_books(&shared.settings()?, &card);
    Ok(axum::Json(CharacterBooks { names }))
}

/// Sets the additional lorebooks (`charLore`) linked to a character.
#[utoipa::path(
    put,
    path = "/characters/{card}/worlds",
    operation_id = "setCharacterWorlds",
    tag = "worlds",
    params(("card" = String, Path, description = "The card's file name without `.png`.")),
    request_body = CharacterBooks,
    responses(
        (status = NO_CONTENT, description = "The additional lorebooks are updated."),
        (status = NOT_FOUND, description = "No card of that name.", body = Failure),
    ),
)]
async fn set_card_worlds(
    State(shared): State<Shared>,
    Path(card): Path<String>,
    Json(books): Json<CharacterBooks>,
) -> Result<StatusCode, Error> {
    let _found = Characters::new(shared.data().clone()).read(&card)?;
    Settings::change::<_, Error>(shared.data(), |settings| {
        worlds::set_extra_books(settings, &card, &books.names);
        Ok(())
    })?;
    Ok(StatusCode::NO_CONTENT)
}

/// The routes over the lorebooks, and over what each one is linked to.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(list))
        .routes(routes!(pick_global))
        .routes(routes!(read_settings, save_settings))
        .routes(routes!(read, save, delete))
        .routes(routes!(rename))
        .routes(routes!(link_card))
        .routes(routes!(list_card_worlds, set_card_worlds))
}
