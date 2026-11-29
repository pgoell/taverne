use std::io;

use axum::extract::rejection::QueryRejection;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::{Code, Error, Failure, Json};
use crate::api::state::Shared;
use crate::store::settings::file::{Settings, SettingsError};
use crate::store::settings::tags::{self, Change, Folder, Tag};

/// What a tag does in the character list when it is a folder.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = tags::Folder)]
pub enum FolderKind {
    /// A plain tag.
    None,
    /// A folder that shows its characters in the list as well.
    Open,
    /// A folder that hides its characters until it is opened.
    Closed,
}

/// A tag, and who carries it.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = tags::Shown)]
pub struct Shown {
    /// The id the characters and groups carry the tag by.
    pub id: String,
    pub name: String,
    pub folder: FolderKind,
    /// The tag's place in a sorted tag list; none puts it after those with
    /// one.
    pub sort_order: Option<i64>,
    /// The background colour, as CSS; empty for the default.
    pub color: String,
    /// The text colour, as CSS; empty for the default.
    pub color2: String,
    /// Whether the tag stays off the character's card in the UI.
    pub hidden_on_card: bool,
    /// When the tag was made, in milliseconds since the Unix epoch.
    pub create_date: Option<i64>,
    /// The stems of the characters that carry it.
    pub characters: Vec<String>,
    /// The ids of the groups that carry it.
    pub groups: Vec<String>,
}

/// The name of a new tag.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = tags::New)]
pub struct New {
    pub name: String,
}

/// The changes to make to a tag; a field left out stays as it is.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
#[schema(as = tags::Changed)]
pub struct Changed {
    pub name: Option<String>,
    pub folder: Option<FolderKind>,
    pub sort_order: Option<i64>,
    pub color: Option<String>,
    pub color2: Option<String>,
    pub hidden_on_card: Option<bool>,
}

/// The characters and groups a tag goes on or comes off, all at once.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
#[schema(as = tags::Members)]
pub struct Members {
    /// Stems of characters.
    pub characters: Vec<String>,
    /// Ids of groups.
    pub groups: Vec<String>,
}

/// What a deleted tag is replaced with.
#[derive(Debug, Default, Deserialize, IntoParams)]
#[serde(default)]
#[into_params(parameter_in = Query)]
pub struct Removal {
    /// The id of a tag to put on everything that carried the deleted one.
    pub merge_into: Option<String>,
}

impl FolderKind {
    fn of(folder: Folder) -> Self {
        match folder {
            Folder::None => Self::None,
            Folder::Open => Self::Open,
            Folder::Closed => Self::Closed,
        }
    }

    fn folder(self) -> Folder {
        match self {
            Self::None => Folder::None,
            Self::Open => Folder::Open,
            Self::Closed => Folder::Closed,
        }
    }
}

impl Shown {
    fn of(tag: Tag, map: &Map<String, Value>) -> Self {
        let mut characters = Vec::new();
        let mut groups = Vec::new();
        for key in map.keys() {
            if !tags::of(map, key).contains(&tag.id) {
                continue;
            }
            match key.strip_suffix(".png") {
                Some(stem) => characters.push(stem.to_owned()),
                None => groups.push(key.clone()),
            }
        }
        Self {
            id: tag.id,
            name: tag.name,
            folder: FolderKind::of(tag.folder),
            sort_order: tag.sort_order,
            color: tag.color,
            color2: tag.color2,
            hidden_on_card: tag.hidden_on_card,
            create_date: tag.create_date,
            characters,
            groups,
        }
    }

    fn found(settings: &Settings, id: &str) -> Result<Self, Error> {
        let tag = tags::all(settings)
            .into_iter()
            .find(|tag| tag.id == id)
            .ok_or_else(missing)?;
        Ok(Self::of(tag, &tags::map(settings)))
    }
}

impl Members {
    fn keys(self) -> Vec<String> {
        self.characters
            .iter()
            .map(|stem| key(stem))
            .chain(self.groups)
            .collect()
    }
}

/// The key SillyTavern's tag map holds the character `<stem>.png` under.
pub(super) fn key(stem: &str) -> String {
    format!("{stem}.png")
}

/// The settings, or none when the data folder has no `settings.json` yet,
/// which a folder SillyTavern never ran on lacks.
pub(super) fn settings(shared: &Shared) -> Result<Option<Settings>, Error> {
    match Settings::read(shared.data()) {
        Err(SettingsError::Io { source, .. }) if source.kind() == io::ErrorKind::NotFound => {
            Ok(None)
        }
        read => Ok(Some(read?)),
    }
}

/// Moves the tags of the character `<old>.png` to `<new>.png`, or drops them
/// when `new` is `None`, writing the settings only when they held any.
pub(super) fn move_tags(shared: &Shared, old: &str, new: Option<&str>) -> Result<(), Error> {
    let Some(mut settings) = settings(shared)? else {
        return Ok(());
    };
    let moved = match new {
        Some(new) => tags::rename_key(&mut settings, &key(old), &key(new)),
        None => tags::forget_key(&mut settings, &key(old)),
    };
    if moved {
        settings.save(shared.data())?;
    }
    Ok(())
}

fn missing() -> Error {
    Error::new(Code::NotFound, "no tag has that id")
}

/// Every tag, in the order the settings hold them, with who carries each.
#[utoipa::path(
    get,
    path = "/tags",
    tag = "tags",
    responses((status = OK, description = "The tags.", body = Vec<Shown>)),
)]
async fn list(State(shared): State<Shared>) -> Result<axum::Json<Vec<Shown>>, Error> {
    let Some(settings) = settings(&shared)? else {
        return Ok(axum::Json(Vec::new()));
    };
    let map = tags::map(&settings);
    let shown = tags::all(&settings)
        .into_iter()
        .map(|tag| Shown::of(tag, &map))
        .collect();
    Ok(axum::Json(shown))
}

/// Makes a tag, as a plain tag after every other in the sort order.
///
/// A tag of that name, without regard to case, is answered instead when
/// there is one, as SillyTavern does, with `200` rather than `201`.
#[utoipa::path(
    post,
    path = "/tags",
    tag = "tags",
    request_body = New,
    responses(
        (status = CREATED, description = "The new tag.", body = Shown),
        (status = OK, description = "The tag of that name that was there already.", body = Shown),
        (status = BAD_REQUEST, description = "The name is empty.", body = Failure),
    ),
)]
async fn create(
    State(shared): State<Shared>,
    Json(new): Json<New>,
) -> Result<(StatusCode, axum::Json<Shown>), Error> {
    let name = new.name.trim();
    if name.is_empty() {
        return Err(Error::new(Code::BadRequest, "a tag needs a name"));
    }
    shared.change_settings(|settings| {
        let before = tags::all(settings).len();
        let tag = tags::create(settings, name, Timestamp::now().as_millisecond());
        let status = if tags::all(settings).len() > before {
            StatusCode::CREATED
        } else {
            StatusCode::OK
        };
        Ok((status, axum::Json(Shown::of(tag, &tags::map(settings)))))
    })
}

/// Renames a tag, makes it a folder or a plain tag again, moves it in the
/// sort order or colours it.
#[utoipa::path(
    patch,
    path = "/tags/{id}",
    tag = "tags",
    params(("id" = String, Path, description = "The tag's id.")),
    request_body = Changed,
    responses(
        (status = OK, description = "The tag as it now stands.", body = Shown),
        (status = NOT_FOUND, description = "No tag has that id.", body = Failure),
    ),
)]
async fn change(
    State(shared): State<Shared>,
    Path(id): Path<String>,
    Json(changed): Json<Changed>,
) -> Result<axum::Json<Shown>, Error> {
    let change = Change {
        name: changed.name,
        folder: changed.folder.map(FolderKind::folder),
        sort_order: changed.sort_order,
        color: changed.color,
        color2: changed.color2,
        hidden_on_card: changed.hidden_on_card,
    };
    shared.change_settings(|settings| {
        let tag = tags::change(settings, &id, change).ok_or_else(missing)?;
        Ok(axum::Json(Shown::of(tag, &tags::map(settings))))
    })
}

/// Deletes a tag and takes it off every character and group, putting
/// `merge_into` on them instead when it is given.
#[utoipa::path(
    delete,
    path = "/tags/{id}",
    tag = "tags",
    params(("id" = String, Path, description = "The tag's id."), Removal),
    responses(
        (status = NO_CONTENT, description = "The tag is gone."),
        (status = BAD_REQUEST, description = "`merge_into` names no other tag.", body = Failure),
        (status = NOT_FOUND, description = "No tag has that id.", body = Failure),
    ),
)]
async fn delete(
    State(shared): State<Shared>,
    Path(id): Path<String>,
    removal: Result<Query<Removal>, QueryRejection>,
) -> Result<StatusCode, Error> {
    let Query(removal) =
        removal.map_err(|refused| Error::new(Code::BadRequest, refused.body_text()))?;
    shared.change_settings(|settings| {
        if let Some(merge) = removal.merge_into.as_deref() {
            let known = tags::all(settings).iter().any(|tag| tag.id == merge);
            if merge == id || !known {
                return Err(Error::new(
                    Code::BadRequest,
                    "merge_into names no other tag",
                ));
            }
        }
        if tags::remove(settings, &id, removal.merge_into.as_deref()) {
            Ok(StatusCode::NO_CONTENT)
        } else {
            Err(missing())
        }
    })
}

/// Puts a tag on characters and groups, each once.
#[utoipa::path(
    post,
    path = "/tags/{id}/assign",
    tag = "tags",
    params(("id" = String, Path, description = "The tag's id.")),
    request_body = Members,
    responses(
        (status = OK, description = "The tag, with who carries it now.", body = Shown),
        (status = NOT_FOUND, description = "No tag has that id.", body = Failure),
    ),
)]
async fn assign(
    State(shared): State<Shared>,
    Path(id): Path<String>,
    Json(members): Json<Members>,
) -> Result<axum::Json<Shown>, Error> {
    shared.change_settings(|settings| {
        Shown::found(settings, &id)?;
        tags::assign(settings, &id, &members.keys());
        Ok(axum::Json(Shown::found(settings, &id)?))
    })
}

/// Takes a tag off characters and groups.
#[utoipa::path(
    post,
    path = "/tags/{id}/unassign",
    tag = "tags",
    params(("id" = String, Path, description = "The tag's id.")),
    request_body = Members,
    responses(
        (status = OK, description = "The tag, with who carries it now.", body = Shown),
        (status = NOT_FOUND, description = "No tag has that id.", body = Failure),
    ),
)]
async fn unassign(
    State(shared): State<Shared>,
    Path(id): Path<String>,
    Json(members): Json<Members>,
) -> Result<axum::Json<Shown>, Error> {
    shared.change_settings(|settings| {
        Shown::found(settings, &id)?;
        tags::unassign(settings, &id, &members.keys());
        Ok(axum::Json(Shown::found(settings, &id)?))
    })
}

/// The routes over the tags.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(list, create))
        .routes(routes!(change, delete))
        .routes(routes!(assign))
        .routes(routes!(unassign))
}
