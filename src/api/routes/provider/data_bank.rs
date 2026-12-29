use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::{Code, Error, Failure, Json};
use crate::api::state::Shared;
use crate::prompt::injection::vectors::bank::{
    self, CHAT_KEY, Shelf, added, disabled, listed, removed, set_disabled,
};
use crate::prompt::injection::vectors::recall::file_collection;
use crate::store::characters::Characters;
use crate::store::data_dir::attachments::Attachments;
use crate::store::index::vectors::Vectors;
use crate::store::settings::file::Settings;

const CARD: &str = "The card's file name without `.png`.";
const CHAT: &str = "The chat's file name without `.jsonl`.";

/// A file of the Data Bank, as SillyTavern lists it and as
/// `POST /api/user/files` answers it.
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
#[schema(as = data_bank::File)]
pub struct Shelved {
    /// Where the file is stored, `/user/files/<name>`.
    pub url: String,
    /// The name it was uploaded under.
    pub name: String,
    /// Its length in bytes.
    #[serde(default)]
    pub size: u64,
    /// When it was uploaded, in milliseconds since the epoch.
    #[serde(default)]
    pub created: i64,
}

/// A file of the Data Bank, and whether it is switched off.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = data_bank::Listed)]
pub struct Listed {
    #[serde(flatten)]
    pub file: Shelved,
    /// Whether chats leave it out.
    pub disabled: bool,
}

/// Which file a removal or a switch names.
#[derive(Debug, Deserialize, IntoParams, ToSchema)]
#[into_params(parameter_in = Query)]
#[schema(as = data_bank::Named)]
pub struct Named {
    /// The file's URL, `/user/files/<name>`.
    pub url: String,
}

/// A file switched off or back on.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = data_bank::Switched)]
pub struct Switched {
    pub url: String,
    pub disabled: bool,
}

fn listing(shared: &Shared, entries: Vec<Value>) -> Result<axum::Json<Vec<Listed>>, Error> {
    let off = disabled(&shared.settings()?);
    let files = entries
        .into_iter()
        .filter_map(|entry| serde_json::from_value::<Shelved>(entry).ok())
        .map(|file| Listed {
            disabled: off.contains(&file.url),
            file,
        })
        .collect();
    Ok(axum::Json(files))
}

/// The file `given` names, once it is known to be a stored file.
fn checked(shared: &Shared, given: Shelved) -> Result<Value, Error> {
    let store = Attachments::new(shared.data().clone());
    if !given.url.starts_with("/user/files/") || !store.exists(&given.url) {
        return Err(Error::new(
            Code::BadRequest,
            format!("no file is stored at {:?}: upload it first", given.url),
        ));
    }
    serde_json::to_value(given).map_err(|error| Error::new(Code::Internal, error.to_string()))
}

/// Deletes the file and its chunks. The file is already off its list, so a
/// file or a store that fails here leaves nothing that names it, and the
/// failure is logged rather than answered.
async fn forget(shared: &Shared, url: &str) {
    if let Err(error) = Attachments::new(shared.data().clone()).delete(url) {
        tracing::warn!(%url, %error, "a Data Bank file was not deleted");
    }
    forget_chunks(shared, url).await;
}

/// Takes the chunks of the file at `url` out of the vector storage. The store
/// is rebuilt from the files, so a failure is logged rather than answered.
pub(crate) async fn forget_chunks(shared: &Shared, url: &str) {
    let collection = file_collection(url);
    if let Err(error) = Vectors::new(shared.data())
        .run(move |store| store.purge(&collection))
        .await
    {
        tracing::warn!(%url, %error, "a file's chunks stay in the vector storage");
    }
}

fn avatar(shared: &Shared, card: &str) -> Result<String, Error> {
    Characters::new(shared.data().clone()).read(card)?;
    Ok(format!("{card}.png"))
}

fn shelved(shared: &Shared, shelf: Shelf<'_>) -> Result<axum::Json<Vec<Listed>>, Error> {
    listing(shared, shelf.entries(&shared.settings()?))
}

fn shelve(
    shared: &Shared,
    shelf: Shelf<'_>,
    given: Shelved,
) -> Result<axum::Json<Vec<Listed>>, Error> {
    let entry = checked(shared, given)?;
    Settings::change::<_, Error>(shared.data(), |settings| {
        shelf.add(settings, entry);
        Ok(())
    })?;
    shelved(shared, shelf)
}

async fn unshelve(shared: &Shared, shelf: Shelf<'_>, url: &str) -> Result<StatusCode, Error> {
    let found =
        Settings::change::<_, Error>(shared.data(), |settings| Ok(shelf.remove(settings, url)))?;
    if !found {
        return Err(missing(url));
    }
    forget(shared, url).await;
    Ok(StatusCode::NO_CONTENT)
}

fn missing(url: &str) -> Error {
    Error::new(
        Code::NotFound,
        format!("the Data Bank holds no file at {url:?}"),
    )
}

/// The global files of the Data Bank, which every chat draws on.
#[utoipa::path(
    get,
    path = "/data-bank",
    operation_id = "listGlobalDataBank",
    tag = "vectors",
    responses((status = OK, description = "The files.", body = [Listed])),
)]
async fn global(State(shared): State<Shared>) -> Result<axum::Json<Vec<Listed>>, Error> {
    shelved(&shared, Shelf::Global)
}

/// Adds a stored file to the global files of the Data Bank.
///
/// Upload the file with `POST /api/user/files` first and send what that
/// answers. A file of the same URL is replaced.
#[utoipa::path(
    post,
    path = "/data-bank",
    operation_id = "addGlobalDataBank",
    tag = "vectors",
    request_body = Shelved,
    responses(
        (status = OK, description = "The files, as they now stand.", body = [Listed]),
        (status = BAD_REQUEST, description = "No file is stored at that URL.", body = Failure),
    ),
)]
async fn add_global(
    State(shared): State<Shared>,
    Json(given): Json<Shelved>,
) -> Result<axum::Json<Vec<Listed>>, Error> {
    shelve(&shared, Shelf::Global, given)
}

/// Takes a file out of the global files of the Data Bank, and deletes it and
/// its chunks, as SillyTavern's `deleteAttachment` does.
#[utoipa::path(
    delete,
    path = "/data-bank",
    operation_id = "removeGlobalDataBank",
    tag = "vectors",
    params(Named),
    responses(
        (status = NO_CONTENT, description = "Gone."),
        (status = NOT_FOUND, description = "The global files hold no such file.", body = Failure),
    ),
)]
async fn remove_global(
    State(shared): State<Shared>,
    Query(named): Query<Named>,
) -> Result<StatusCode, Error> {
    unshelve(&shared, Shelf::Global, &named.url).await
}

/// Switches a file of the Data Bank off, so no chat draws on it, or back on.
#[utoipa::path(
    put,
    path = "/data-bank/disabled",
    operation_id = "switchDataBank",
    tag = "vectors",
    request_body = Switched,
    responses((status = NO_CONTENT, description = "Switched.")),
)]
async fn switch(
    State(shared): State<Shared>,
    Json(switched): Json<Switched>,
) -> Result<StatusCode, Error> {
    Settings::change::<_, Error>(shared.data(), |settings| {
        set_disabled(settings, &switched.url, switched.disabled);
        Ok(())
    })?;
    Ok(StatusCode::NO_CONTENT)
}

/// The files of the Data Bank every chat with one character draws on.
#[utoipa::path(
    get,
    path = "/characters/{card}/data-bank",
    operation_id = "listCharacterDataBank",
    tag = "vectors",
    params(("card" = String, Path, description = CARD)),
    responses(
        (status = OK, description = "The files.", body = [Listed]),
        (status = NOT_FOUND, description = "No such card.", body = Failure),
    ),
)]
async fn character(
    State(shared): State<Shared>,
    Path(card): Path<String>,
) -> Result<axum::Json<Vec<Listed>>, Error> {
    let avatar = avatar(&shared, &card)?;
    shelved(&shared, Shelf::Character(&avatar))
}

/// Adds a stored file to one character's files of the Data Bank.
#[utoipa::path(
    post,
    path = "/characters/{card}/data-bank",
    operation_id = "addCharacterDataBank",
    tag = "vectors",
    params(("card" = String, Path, description = CARD)),
    request_body = Shelved,
    responses(
        (status = OK, description = "The files, as they now stand.", body = [Listed]),
        (status = BAD_REQUEST, description = "No file is stored at that URL.", body = Failure),
        (status = NOT_FOUND, description = "No such card.", body = Failure),
    ),
)]
async fn add_character(
    State(shared): State<Shared>,
    Path(card): Path<String>,
    Json(given): Json<Shelved>,
) -> Result<axum::Json<Vec<Listed>>, Error> {
    let avatar = avatar(&shared, &card)?;
    shelve(&shared, Shelf::Character(&avatar), given)
}

/// Takes a file out of one character's files of the Data Bank, and deletes
/// it and its chunks.
#[utoipa::path(
    delete,
    path = "/characters/{card}/data-bank",
    operation_id = "removeCharacterDataBank",
    tag = "vectors",
    params(("card" = String, Path, description = CARD), Named),
    responses(
        (status = NO_CONTENT, description = "Gone."),
        (status = NOT_FOUND, description = "No such card, or its files hold no such file.", body = Failure),
    ),
)]
async fn remove_character(
    State(shared): State<Shared>,
    Path(card): Path<String>,
    Query(named): Query<Named>,
) -> Result<StatusCode, Error> {
    let avatar = avatar(&shared, &card)?;
    unshelve(&shared, Shelf::Character(&avatar), &named.url).await
}

fn chat_entries(shared: &Shared, card: &str, chat: &str) -> Result<Vec<Value>, Error> {
    let held = shared.chats().read(card, chat)?;
    let metadata = held.header().and_then(|header| header.metadata());
    Ok(listed(metadata.and_then(|metadata| metadata.get(CHAT_KEY))))
}

fn write_chat(shared: &Shared, card: &str, chat: &str, list: Value) -> Result<(), Error> {
    shared
        .chats()
        .set_metadata(card, chat, CHAT_KEY, Some(list))?;
    Ok(())
}

/// The files of the Data Bank one chat alone draws on.
#[utoipa::path(
    get,
    path = "/characters/{card}/chats/{chat}/data-bank",
    operation_id = "listChatDataBank",
    tag = "vectors",
    params(("card" = String, Path, description = CARD), ("chat" = String, Path, description = CHAT)),
    responses(
        (status = OK, description = "The files.", body = [Listed]),
        (status = NOT_FOUND, description = "No such chat.", body = Failure),
    ),
)]
async fn chat(
    State(shared): State<Shared>,
    Path((card, chat)): Path<(String, String)>,
) -> Result<axum::Json<Vec<Listed>>, Error> {
    listing(&shared, chat_entries(&shared, &card, &chat)?)
}

/// Adds a stored file to one chat's files of the Data Bank.
#[utoipa::path(
    post,
    path = "/characters/{card}/chats/{chat}/data-bank",
    operation_id = "addChatDataBank",
    tag = "vectors",
    params(("card" = String, Path, description = CARD), ("chat" = String, Path, description = CHAT)),
    request_body = Shelved,
    responses(
        (status = OK, description = "The files, as they now stand.", body = [Listed]),
        (status = BAD_REQUEST, description = "No file is stored at that URL.", body = Failure),
        (status = NOT_FOUND, description = "No such chat.", body = Failure),
    ),
)]
async fn add_chat(
    State(shared): State<Shared>,
    Path((card, chat)): Path<(String, String)>,
    Json(given): Json<Shelved>,
) -> Result<axum::Json<Vec<Listed>>, Error> {
    let entry = checked(&shared, given)?;
    let entries = chat_entries(&shared, &card, &chat)?;
    write_chat(
        &shared,
        &card,
        &chat,
        added(Some(&Value::from(entries)), entry),
    )?;
    listing(&shared, chat_entries(&shared, &card, &chat)?)
}

/// Takes a file out of one chat's files of the Data Bank, and deletes it and
/// its chunks.
#[utoipa::path(
    delete,
    path = "/characters/{card}/chats/{chat}/data-bank",
    operation_id = "removeChatDataBank",
    tag = "vectors",
    params(("card" = String, Path, description = CARD), ("chat" = String, Path, description = CHAT), Named),
    responses(
        (status = NO_CONTENT, description = "Gone."),
        (status = NOT_FOUND, description = "No such chat, or its files hold no such file.", body = Failure),
    ),
)]
async fn remove_chat(
    State(shared): State<Shared>,
    Path((card, chat)): Path<(String, String)>,
    Query(named): Query<Named>,
) -> Result<StatusCode, Error> {
    let entries = chat_entries(&shared, &card, &chat)?;
    let (list, found) = removed(Some(&Value::from(entries)), &named.url);
    if !found {
        return Err(missing(&named.url));
    }
    write_chat(&shared, &card, &chat, list)?;
    Settings::change::<_, Error>(shared.data(), |settings| {
        bank::set_disabled(settings, &named.url, false);
        Ok(())
    })?;
    forget(&shared, &named.url).await;
    Ok(StatusCode::NO_CONTENT)
}

/// The routes over the Data Bank.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(global, add_global, remove_global))
        .routes(routes!(switch))
        .routes(routes!(character, add_character, remove_character))
        .routes(routes!(chat, add_chat, remove_chat))
}
