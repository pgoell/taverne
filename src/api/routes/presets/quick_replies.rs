use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::{Code, Error, Failure, Json};
use crate::api::state::Shared;
use crate::format::quick_reply::Set;
use crate::store::data_dir::Kind;
use crate::store::presets::folder::Folder;
use crate::store::settings::file::Settings;
use crate::store::settings::quick_replies::{
    self, CHAT_METADATA, Config, SetLink, Switches as Stored,
};
use crate::store::settings::tags;

/// Every quick reply set of the `QuickReplies` folder.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = quick_replies::Listed)]
pub struct Listed {
    pub names: Vec<String>,
}

/// The name to move a set to.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = quick_replies::Renamed)]
pub struct Renamed {
    pub name: String,
}

/// One set of a set list: which set, and whether its buttons are shown.
#[derive(Debug, Deserialize, Serialize, ToSchema)]
#[schema(as = quick_replies::Shown)]
pub struct Shown {
    /// The name of a set, whether or not a file of that name is there.
    pub set: String,
    #[serde(default = "shown")]
    pub is_visible: bool,
}

fn shown() -> bool {
    true
}

/// The sets a set list holds, in the order their buttons are drawn in.
#[derive(Debug, Deserialize, Serialize, ToSchema)]
#[schema(as = quick_replies::Picked)]
pub struct Picked {
    pub sets: Vec<Shown>,
}

/// The switches of the quick reply bar.
#[derive(Debug, Deserialize, Serialize, ToSchema)]
#[schema(as = quick_replies::Switched)]
pub struct Switched {
    /// Whether the quick reply bar is shown at all.
    pub is_enabled: bool,
    /// Whether every set's buttons share one row rather than a row each.
    pub is_combined: bool,
    /// Whether the bar stands in a window of its own.
    pub is_popout: bool,
    /// Whether the button that opens that window is shown.
    pub show_popout_button: bool,
}

/// The quick reply settings every chat starts from.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = quick_replies::Setup)]
pub struct Setup {
    pub switches: Switched,
    /// The sets every chat shows, on top of the character's and the chat's own.
    pub sets: Vec<Shown>,
}

/// Every quick reply set the `QuickReplies` folder holds.
#[utoipa::path(
    get,
    path = "/quick-replies/sets",
    operation_id = "listQuickReplySets",
    tag = "quick-replies",
    responses((status = OK, description = "The sets.", body = Listed)),
)]
async fn list(State(shared): State<Shared>) -> Result<axum::Json<Listed>, Error> {
    Ok(axum::Json(Listed {
        names: sets(&shared).names()?,
    }))
}

/// One quick reply set, as its file holds it.
///
/// Every key of the file comes back, in the order the file has them, so that a
/// client can send it back unchanged. A set SillyTavern wrote before its quick
/// reply rewrite comes back migrated, as SillyTavern itself reads it.
#[utoipa::path(
    get,
    path = "/quick-replies/sets/{name}",
    operation_id = "readQuickReplySet",
    tag = "quick-replies",
    params(("name" = String, Path, description = "The set's name.")),
    responses(
        (status = OK, description = "The set's keys.", body = HashMap<String, Value>),
        (status = NOT_FOUND, description = "No set of that name.", body = Failure),
    ),
)]
async fn read(
    State(shared): State<Shared>,
    Path(name): Path<String>,
) -> Result<axum::Json<Map<String, Value>>, Error> {
    let fields = sets(&shared).read(&name)?;
    Ok(axum::Json(Set::from_fields(&fields).to_fields()))
}

/// Writes a quick reply set, over a set of that name if there is one.
///
/// The keys are written in the order they arrive, with the bytes
/// SillyTavern's own save writes, so a set read through this API and sent back
/// lands as the same file. The `name` key is set to the name in the path,
/// since SillyTavern knows a set by that key rather than by its file name.
#[utoipa::path(
    put,
    path = "/quick-replies/sets/{name}",
    operation_id = "saveQuickReplySet",
    tag = "quick-replies",
    params(("name" = String, Path, description = "The set's name.")),
    request_body = HashMap<String, Value>,
    responses(
        (status = NO_CONTENT, description = "The set is written."),
        (status = BAD_REQUEST, description = "The body is no JSON object.", body = Failure),
    ),
)]
async fn save(
    State(shared): State<Shared>,
    Path(name): Path<String>,
    Json(body): Json<Value>,
) -> Result<StatusCode, Error> {
    let Value::Object(mut fields) = body else {
        return Err(Error::new(
            Code::BadRequest,
            "a quick reply set is a JSON object of its keys",
        ));
    };
    fields.insert("name".into(), Value::String(name.clone()));
    sets(&shared).save(&name, &fields)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Moves a quick reply set to another name, its file and its `name` key both.
///
/// The set lists that name the old set are left alone, so a set a list names
/// goes missing from it until the list is written again, which is what
/// SillyTavern's own rename leaves behind.
#[utoipa::path(
    put,
    path = "/quick-replies/sets/{name}/name",
    operation_id = "renameQuickReplySet",
    tag = "quick-replies",
    params(("name" = String, Path, description = "The set's name.")),
    request_body = Renamed,
    responses(
        (status = NO_CONTENT, description = "The set is moved."),
        (status = BAD_REQUEST, description = "A set of the new name is already there.", body = Failure),
        (status = NOT_FOUND, description = "No set of that name.", body = Failure),
    ),
)]
async fn rename(
    State(shared): State<Shared>,
    Path(name): Path<String>,
    Json(renamed): Json<Renamed>,
) -> Result<StatusCode, Error> {
    let sets = sets(&shared);
    sets.rename(&name, &renamed.name)?;
    let mut fields = sets.read(&renamed.name)?;
    fields.insert("name".into(), Value::String(renamed.name.clone()));
    sets.save(&renamed.name, &fields)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Deletes a quick reply set.
#[utoipa::path(
    delete,
    path = "/quick-replies/sets/{name}",
    operation_id = "deleteQuickReplySet",
    tag = "quick-replies",
    params(("name" = String, Path, description = "The set's name.")),
    responses(
        (status = NO_CONTENT, description = "The set is gone."),
        (status = NOT_FOUND, description = "No set of that name.", body = Failure),
    ),
)]
async fn delete(
    State(shared): State<Shared>,
    Path(name): Path<String>,
) -> Result<StatusCode, Error> {
    sets(&shared).delete(&name)?;
    Ok(StatusCode::NO_CONTENT)
}

/// The switches of the quick reply bar, and the sets every chat shows.
#[utoipa::path(
    get,
    path = "/quick-replies/settings",
    operation_id = "readQuickReplySettings",
    tag = "quick-replies",
    responses((status = OK, description = "The settings.", body = Setup)),
)]
async fn read_settings(State(shared): State<Shared>) -> Result<axum::Json<Setup>, Error> {
    let settings = shared.settings()?;
    Ok(axum::Json(Setup {
        switches: switched(quick_replies::switches(&settings)),
        sets: listed(&quick_replies::config(&settings)),
    }))
}

/// Sets the switches of the quick reply bar.
#[utoipa::path(
    put,
    path = "/quick-replies/settings/switches",
    operation_id = "setQuickReplySwitches",
    tag = "quick-replies",
    request_body = Switched,
    responses((status = NO_CONTENT, description = "The switches are written.")),
)]
async fn set_switches(
    State(shared): State<Shared>,
    Json(want): Json<Switched>,
) -> Result<StatusCode, Error> {
    Settings::change::<_, Error>(shared.data(), |settings| {
        quick_replies::set_switches(settings, stored(&want));
        Ok(())
    })?;
    Ok(StatusCode::NO_CONTENT)
}

/// Picks the sets every chat shows, and the order their buttons are drawn in.
///
/// A name no file has is written as SillyTavern writes it, and SillyTavern
/// leaves it out of the bar until a set has it.
#[utoipa::path(
    put,
    path = "/quick-replies/settings/sets",
    operation_id = "pickQuickReplySets",
    tag = "quick-replies",
    request_body = Picked,
    responses((status = NO_CONTENT, description = "The set list is written.")),
)]
async fn pick_sets(
    State(shared): State<Shared>,
    Json(picked): Json<Picked>,
) -> Result<StatusCode, Error> {
    Settings::change::<_, Error>(shared.data(), |settings| {
        let mut config = quick_replies::config(settings);
        config.set_list = chosen(picked.sets);
        quick_replies::set_config(settings, &config);
        Ok(())
    })?;
    Ok(StatusCode::NO_CONTENT)
}

/// The sets one character shows on top of the ones every chat shows.
#[utoipa::path(
    get,
    path = "/characters/{card}/quick-replies",
    operation_id = "readCharacterQuickReplies",
    tag = "quick-replies",
    params(("card" = String, Path, description = "The card's file name without `.png`.")),
    responses((status = OK, description = "The character's set list.", body = Picked)),
)]
async fn read_character(
    State(shared): State<Shared>,
    Path(card): Path<String>,
) -> Result<axum::Json<Picked>, Error> {
    let settings = shared.settings()?;
    let config = quick_replies::character_config(&settings, &tags::character_key(&card));
    Ok(axum::Json(Picked {
        sets: listed(&config),
    }))
}

/// Picks the sets one character shows on top of the ones every chat shows.
///
/// An empty list takes the character out of the settings, which is what
/// SillyTavern's own save does with a character that shows no set of its own.
#[utoipa::path(
    put,
    path = "/characters/{card}/quick-replies",
    operation_id = "pickCharacterQuickReplies",
    tag = "quick-replies",
    params(("card" = String, Path, description = "The card's file name without `.png`.")),
    request_body = Picked,
    responses((status = NO_CONTENT, description = "The set list is written.")),
)]
async fn pick_character(
    State(shared): State<Shared>,
    Path(card): Path<String>,
    Json(picked): Json<Picked>,
) -> Result<StatusCode, Error> {
    let avatar = tags::character_key(&card);
    Settings::change::<_, Error>(shared.data(), |settings| {
        let mut config = quick_replies::character_config(settings, &avatar);
        config.set_list = chosen(picked.sets);
        quick_replies::set_character_config(settings, &avatar, &config);
        Ok(())
    })?;
    Ok(StatusCode::NO_CONTENT)
}

/// The sets one chat shows on top of the ones every chat and its character
/// show, which live in the chat's own `chat_metadata`.
#[utoipa::path(
    get,
    path = "/characters/{card}/chats/{chat}/quick-replies",
    operation_id = "readChatQuickReplies",
    tag = "quick-replies",
    params(
        ("card" = String, Path, description = "The card's file name without `.png`."),
        ("chat" = String, Path, description = "The chat's file name without `.jsonl`."),
    ),
    responses(
        (status = OK, description = "The chat's set list.", body = Picked),
        (status = NOT_FOUND, description = "No such chat.", body = Failure),
    ),
)]
async fn read_chat(
    State(shared): State<Shared>,
    Path((card, chat)): Path<(String, String)>,
) -> Result<axum::Json<Picked>, Error> {
    let held = shared.chats().read(card.as_str(), &chat)?;
    let found = held
        .header()
        .and_then(|header| header.metadata())
        .and_then(|metadata| metadata.get(CHAT_METADATA))
        .cloned();
    let config = Config::from_value(found.as_ref());
    Ok(axum::Json(Picked {
        sets: listed(&config),
    }))
}

/// Picks the sets one chat shows on top of the ones every chat and its
/// character show.
///
/// The list goes in the chat's `chat_metadata.quickReply`, where SillyTavern
/// keeps it, so the same chat shows the same sets there.
#[utoipa::path(
    put,
    path = "/characters/{card}/chats/{chat}/quick-replies",
    operation_id = "pickChatQuickReplies",
    tag = "quick-replies",
    params(
        ("card" = String, Path, description = "The card's file name without `.png`."),
        ("chat" = String, Path, description = "The chat's file name without `.jsonl`."),
    ),
    request_body = Picked,
    responses(
        (status = NO_CONTENT, description = "The set list is written."),
        (status = NOT_FOUND, description = "No such chat.", body = Failure),
    ),
)]
async fn pick_chat(
    State(shared): State<Shared>,
    Path((card, chat)): Path<(String, String)>,
    Json(picked): Json<Picked>,
) -> Result<StatusCode, Error> {
    let held = shared.chats().read(card.as_str(), &chat)?;
    let found = held
        .header()
        .and_then(|header| header.metadata())
        .and_then(|metadata| metadata.get(CHAT_METADATA))
        .cloned();
    let mut config = Config::from_value(found.as_ref());
    config.set_list = chosen(picked.sets);
    shared
        .chats()
        .set_metadata(card.as_str(), &chat, CHAT_METADATA, Some(config.to_value()))?;
    Ok(StatusCode::NO_CONTENT)
}

fn sets(shared: &Shared) -> Folder<'_> {
    Folder::new(shared.data(), Kind::QuickReplies)
}

fn listed(config: &Config) -> Vec<Shown> {
    config
        .set_list
        .iter()
        .map(|link| Shown {
            set: link.set.clone(),
            is_visible: link.is_visible,
        })
        .collect()
}

fn chosen(sets: Vec<Shown>) -> Vec<SetLink> {
    sets.into_iter()
        .map(|shown| SetLink::new(shown.set, shown.is_visible))
        .collect()
}

fn switched(switches: Stored) -> Switched {
    Switched {
        is_enabled: switches.is_enabled,
        is_combined: switches.is_combined,
        is_popout: switches.is_popout,
        show_popout_button: switches.show_popout_button,
    }
}

fn stored(switched: &Switched) -> Stored {
    Stored {
        is_enabled: switched.is_enabled,
        is_combined: switched.is_combined,
        is_popout: switched.is_popout,
        show_popout_button: switched.show_popout_button,
    }
}

/// The routes over the quick reply sets and the sets each chat shows.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(list))
        .routes(routes!(read_settings))
        .routes(routes!(set_switches))
        .routes(routes!(pick_sets))
        .routes(routes!(rename))
        .routes(routes!(read, save, delete))
        .routes(routes!(read_character, pick_character))
        .routes(routes!(read_chat, pick_chat))
}
