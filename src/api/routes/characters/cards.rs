use std::cmp::Reverse;
use std::collections::HashSet;

use axum::body::Bytes;
use axum::extract::rejection::QueryRejection;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use super::pictures::LARGEST_PICTURE;
use super::tags::{move_tags, settings};
use crate::api::error::{Code, Error, Failure, Json};
use crate::api::state::Shared;
use crate::format::card::Card;
use crate::store::characters::{Character, Characters, Chats};
use crate::store::index::CardEntry;
use crate::store::settings::file::Settings;
use crate::store::settings::tags;
use crate::store::worlds;

/// A character as the list shows it, read from the index rather than the PNG.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = characters::Entry)]
pub struct Entry {
    /// The card's file name without `.png`, which names the character in
    /// every other route.
    pub stem: String,
    pub name: String,
    pub tags: Vec<String>,
    /// Whether the card is a favourite.
    pub fav: bool,
    /// The ids of the tags the settings give the character, which the tags
    /// routes name.
    pub tag_ids: Vec<String>,
    /// The card's `create_date`, in whichever form the card holds it: an ISO
    /// time from a recent SillyTavern, other text or a number from older ones.
    #[schema(value_type = Option<Value>)]
    pub create_date: Option<Value>,
    /// The PNG's last change, in milliseconds since the Unix epoch.
    pub modified: i64,
    /// The PNG's length in bytes.
    pub size: u64,
}

/// One page of the characters that match.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = characters::Listed)]
pub struct Listed {
    pub characters: Vec<Entry>,
    /// How many characters match, on every page together.
    pub total: usize,
}

/// What the list is ordered by.
#[derive(Clone, Copy, Debug, Default, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = characters::Sort)]
pub enum Sort {
    /// The name, without regard to case.
    #[default]
    Name,
    /// The card's `create_date` where it holds an ISO time, else the PNG's
    /// last change.
    Created,
    /// The PNG's last change.
    Modified,
    /// Favourites first, then the name.
    Favourite,
}

/// Which way the list runs.
#[derive(Clone, Copy, Debug, Default, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = characters::Direction)]
pub enum Direction {
    #[default]
    Asc,
    Desc,
}

/// Which characters the list holds, in which order, and which page of them.
#[derive(Debug, Default, Deserialize, IntoParams)]
#[serde(default)]
#[into_params(parameter_in = Query)]
pub struct Filter {
    /// Words the name or a tag holds, each of them, without regard to case.
    pub search: Option<String>,
    /// A tag the card carries, matched whole and without regard to case.
    pub tag: Option<String>,
    /// The id of a tag the settings give the character.
    pub tag_id: Option<String>,
    /// Only favourites when true, only the others when false.
    pub favourite: Option<bool>,
    #[param(inline)]
    pub sort: Sort,
    #[param(inline)]
    pub direction: Direction,
    /// How many matching characters to skip.
    pub offset: usize,
    /// How many characters the page holds at most; every one when left out.
    pub limit: Option<usize>,
}

/// What [`delete`] does with the character's chats.
#[derive(Debug, Default, Deserialize, IntoParams)]
#[serde(default)]
#[into_params(parameter_in = Query)]
pub struct Removal {
    /// Deletes the character's chats folder too, else it stays.
    pub chats: bool,
}

/// Characters to delete together.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = characters::Doomed)]
pub struct Doomed {
    /// The stems of the cards.
    pub characters: Vec<String>,
    /// Deletes their chats folders too, else they stay.
    #[serde(default)]
    pub chats: bool,
}

/// The new name of a character.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = characters::Renamed)]
pub struct Renamed {
    pub name: String,
}

/// A character's card.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = characters::Shown)]
pub struct Shown {
    /// The card's file name without `.png`.
    pub stem: String,
    /// The card as SillyTavern writes it: the V2 fields in `data`, their V1
    /// copies at the top, and every key taverne does not know where the card
    /// held it.
    #[schema(value_type = Object)]
    pub card: Value,
}

impl Shown {
    pub(super) fn of(found: &Character) -> Self {
        Self {
            stem: found.stem.clone(),
            card: found.card.to_value(),
        }
    }
}

impl Entry {
    fn of(entry: CardEntry, map: &Map<String, Value>) -> Self {
        Self {
            tag_ids: tags::of(map, &tags::character_key(&entry.stem)),
            fav: entry.fav,
            modified: entry.modified.as_millisecond(),
            stem: entry.stem,
            name: entry.name,
            tags: entry.tags,
            create_date: entry.create_date,
            size: entry.size,
        }
    }

    fn created(&self) -> i64 {
        self.create_date
            .as_ref()
            .and_then(Value::as_str)
            .and_then(|text| text.parse::<Timestamp>().ok())
            .map_or(self.modified, |when| when.as_millisecond())
    }

    fn matches(&self, filter: &Filter) -> bool {
        let carried = filter
            .tag_id
            .as_ref()
            .is_none_or(|wanted| self.tag_ids.contains(wanted));
        let favoured = filter.favourite.is_none_or(|wanted| self.fav == wanted);
        let tagged = filter.tag.as_deref().is_none_or(|wanted| {
            let wanted = wanted.to_lowercase();
            self.tags.iter().any(|tag| tag.to_lowercase() == wanted)
        });
        let found = filter.search.as_deref().is_none_or(|words| {
            let haystack = format!("{} {}", self.name, self.tags.join(" ")).to_lowercase();
            words
                .to_lowercase()
                .split_whitespace()
                .all(|word| haystack.contains(word))
        });
        carried && favoured && tagged && found
    }

    /// What `sort` orders the entry by, with its stem last to settle ties.
    fn key(&self, sort: Sort) -> (Reverse<bool>, i64, String, String) {
        let (fav, number, text) = match sort {
            Sort::Name => (false, 0, self.name.to_lowercase()),
            Sort::Created => (false, self.created(), String::new()),
            Sort::Modified => (false, self.modified, String::new()),
            Sort::Favourite => (self.fav, 0, self.name.to_lowercase()),
        };
        (Reverse(fav), number, text, self.stem.clone())
    }
}

/// The characters, from the index, without opening a PNG.
///
/// The index catches up with every PNG that changed since it last looked
/// before it answers, so a card SillyTavern wrote shows up here too.
#[utoipa::path(
    get,
    path = "/characters",
    operation_id = "listCharacters",
    tag = "characters",
    params(Filter),
    responses(
        (status = OK, description = "The page of matching characters.", body = Listed),
        (status = BAD_REQUEST, description = "A parameter cannot be read.", body = Failure),
    ),
)]
async fn list(
    State(shared): State<Shared>,
    filter: Result<Query<Filter>, QueryRejection>,
) -> Result<axum::Json<Listed>, Error> {
    let Query(filter) =
        filter.map_err(|refused| Error::new(Code::BadRequest, refused.body_text()))?;
    let listed = tokio::task::spawn_blocking(move || -> Result<Listed, Error> {
        let map = settings(&shared)?
            .map(|settings| tags::map(&settings))
            .unwrap_or_default();
        let mut matching: Vec<Entry> = shared
            .index()?
            .characters()?
            .into_iter()
            .map(|entry| Entry::of(entry, &map))
            .filter(|entry| entry.matches(&filter))
            .collect();
        match filter.direction {
            Direction::Asc => matching.sort_by_cached_key(|entry| entry.key(filter.sort)),
            Direction::Desc => {
                matching.sort_by_cached_key(|entry| Reverse(entry.key(filter.sort)));
            }
        }
        let total = matching.len();
        let characters = matching
            .into_iter()
            .skip(filter.offset)
            .take(filter.limit.unwrap_or(usize::MAX))
            .collect();
        Ok(Listed { characters, total })
    })
    .await
    .map_err(|_| Error::new(Code::Internal, "the server failed to list characters"))??;
    Ok(axum::Json(listed))
}

/// Creates a character, from its fields or from a PNG card.
///
/// A JSON body is a card in any of the V1, V2 or V3 shapes, which goes into a
/// default picture. An `image/png` body is a card SillyTavern or another tool
/// exported, which is imported with its picture and every key it carries,
/// and is not a favourite. Either way the file is named after the card's
/// name, with a number behind it when that name is taken, and the card gets
/// the `chat` and `create_date` SillyTavern gives a new character.
#[utoipa::path(
    post,
    path = "/characters",
    operation_id = "createCharacter",
    tag = "characters",
    request_body(content(
        (HashMap<String, Value> = "application/json"),
        (Vec<u8> = "image/png"),
    )),
    responses(
        (status = CREATED, description = "The new character.", body = Shown),
        (status = BAD_REQUEST, description = "The body is no card, or its name names no file.", body = Failure),
    ),
)]
async fn create(
    State(shared): State<Shared>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<(StatusCode, axum::Json<Shown>), Error> {
    let png = headers
        .get(header::CONTENT_TYPE)
        .and_then(|kind| kind.to_str().ok())
        .is_some_and(|kind| kind.starts_with("image/png"));
    let shown = tokio::task::spawn_blocking(move || -> Result<Shown, Error> {
        let made = if png {
            cards(&shared).import(&body)?
        } else {
            let raw: Value = serde_json::from_slice(&body)
                .map_err(|refused| Error::new(Code::BadRequest, refused.to_string()))?;
            let fields = object(raw, "a card is a JSON object of its fields")?;
            cards(&shared).create(&Card::from_value(&Value::Object(fields)), None)?
        };
        Ok(Shown::of(&made))
    })
    .await??;
    Ok((StatusCode::CREATED, axum::Json(shown)))
}

/// One character's card.
#[utoipa::path(
    get,
    path = "/characters/{card}",
    operation_id = "readCharacter",
    tag = "characters",
    params(("card" = String, Path, description = "The card's file name without `.png`.")),
    responses(
        (status = OK, description = "The card.", body = Shown),
        (status = NOT_FOUND, description = "No such card.", body = Failure),
    ),
)]
async fn read(
    State(shared): State<Shared>,
    Path(card): Path<String>,
) -> Result<axum::Json<Shown>, Error> {
    let shown = tokio::task::spawn_blocking(move || -> Result<Shown, Error> {
        Ok(Shown::of(&cards(&shared).read(&card)?))
    })
    .await
    .map_err(|_| Error::new(Code::Internal, "the server failed to read a character"))??;
    Ok(axum::Json(shown))
}

/// Changes the fields of a card and keeps its picture and its file name.
///
/// The body holds the V2 fields to change, by their names in `data`, such as
/// `description` or `alternate_greetings`; a field it leaves out stays as it
/// is. `extensions` is merged one level deep, so `{"extensions": {"fav": true}}`
/// leaves the other extensions in place. A field of the wrong type is taken as
/// missing, as SillyTavern reads it. Changing `name` here leaves the file name
/// alone; the rename route moves the file.
#[utoipa::path(
    patch,
    path = "/characters/{card}",
    operation_id = "changeCharacter",
    tag = "characters",
    params(("card" = String, Path, description = "The card's file name without `.png`.")),
    request_body = HashMap<String, Value>,
    responses(
        (status = OK, description = "The card as it now stands.", body = Shown),
        (status = BAD_REQUEST, description = "The body is no JSON object.", body = Failure),
        (status = NOT_FOUND, description = "No such card.", body = Failure),
    ),
)]
async fn change(
    State(shared): State<Shared>,
    Path(card): Path<String>,
    Json(body): Json<Value>,
) -> Result<axum::Json<Shown>, Error> {
    let fields = object(body, "the fields to change are a JSON object")?;
    let cards = cards(&shared);
    let mut found = cards.read(&card)?;
    found.card = changed(&found.card, fields);
    cards.edit(&card, &found.card)?;
    Ok(axum::Json(Shown::of(&found)))
}

/// Renames a character, moving its PNG and its chats folder to the new name.
///
/// When a card of that name is there already, the file gets a number behind
/// the name, as SillyTavern names it, so the answer carries the new stem.
#[utoipa::path(
    post,
    path = "/characters/{card}/rename",
    operation_id = "renameCharacter",
    tag = "characters",
    params(("card" = String, Path, description = "The card's file name without `.png`.")),
    request_body = Renamed,
    responses(
        (status = OK, description = "The card under its new name.", body = Shown),
        (status = BAD_REQUEST, description = "No file can be named that.", body = Failure),
        (status = NOT_FOUND, description = "No such card.", body = Failure),
    ),
)]
async fn rename(
    State(shared): State<Shared>,
    Path(card): Path<String>,
    Json(renamed): Json<Renamed>,
) -> Result<axum::Json<Shown>, Error> {
    let moved = cards(&shared).rename(&card, &renamed.name)?;
    if moved.stem != card {
        move_tags(&shared, &card, Some(&moved.stem))?;
        Settings::change::<_, Error>(shared.data(), |settings| {
            worlds::rename_character(settings, &card, Some(&moved.stem));
            Ok(())
        })?;
    }
    Ok(axum::Json(Shown::of(&moved)))
}

/// Deletes a character's PNG, and its chats when asked to.
#[utoipa::path(
    delete,
    path = "/characters/{card}",
    operation_id = "deleteCharacter",
    tag = "characters",
    params(
        ("card" = String, Path, description = "The card's file name without `.png`."),
        Removal,
    ),
    responses(
        (status = NO_CONTENT, description = "The character is gone."),
        (status = NOT_FOUND, description = "No such card.", body = Failure),
    ),
)]
async fn delete(
    State(shared): State<Shared>,
    Path(card): Path<String>,
    removal: Result<Query<Removal>, QueryRejection>,
) -> Result<StatusCode, Error> {
    let Query(removal) =
        removal.map_err(|refused| Error::new(Code::BadRequest, refused.body_text()))?;
    let chats = if removal.chats {
        Chats::Delete
    } else {
        Chats::Keep
    };
    cards(&shared).delete(&card, chats)?;
    move_tags(&shared, &card, None)?;
    Settings::change::<_, Error>(shared.data(), |settings| {
        worlds::rename_character(settings, &card, None);
        Ok(())
    })?;
    Ok(StatusCode::NO_CONTENT)
}

/// Deletes several characters, and their chats when asked to, as
/// SillyTavern's bulk delete does, with their tags.
///
/// Every card is looked up before any is deleted, so a stem that names no
/// card deletes nothing.
#[utoipa::path(
    delete,
    path = "/characters",
    operation_id = "deleteCharacters",
    tag = "characters",
    request_body = Doomed,
    responses(
        (status = NO_CONTENT, description = "The characters are gone."),
        (status = NOT_FOUND, description = "A stem names no card.", body = Failure),
    ),
)]
async fn delete_many(
    State(shared): State<Shared>,
    Json(mut doomed): Json<Doomed>,
) -> Result<StatusCode, Error> {
    let mut named = HashSet::new();
    doomed.characters.retain(|card| named.insert(card.clone()));
    tokio::task::spawn_blocking(move || delete_all(&shared, &doomed)).await??;
    Ok(StatusCode::NO_CONTENT)
}

/// Deletes every card `doomed` names, then forgets the tags and lorebook
/// links of the ones deleted in one write of the settings, also when a delete
/// failed part way.
fn delete_all(shared: &Shared, doomed: &Doomed) -> Result<(), Error> {
    let cards = cards(shared);
    for card in &doomed.characters {
        cards.read(card)?;
    }
    let chats = if doomed.chats {
        Chats::Delete
    } else {
        Chats::Keep
    };
    let mut deleted = 0;
    let mut failed = None;
    for card in &doomed.characters {
        match cards.delete(card, chats) {
            Ok(()) => deleted += 1,
            Err(error) => {
                failed = Some(error);
                break;
            }
        }
    }
    if deleted > 0 {
        Settings::change::<_, Error>(shared.data(), |settings| {
            for card in &doomed.characters[..deleted] {
                tags::forget_key(settings, &tags::character_key(card));
                worlds::rename_character(settings, card, None);
            }
            Ok(())
        })?;
    }
    failed.map_or(Ok(()), |error| Err(error.into()))
}

pub(crate) fn cards(shared: &Shared) -> Characters {
    Characters::new(shared.data().clone())
}

fn object(body: Value, refusal: &str) -> Result<Map<String, Value>, Error> {
    match body {
        Value::Object(fields) => Ok(fields),
        _ => Err(Error::new(Code::BadRequest, refusal)),
    }
}

/// `card` with `fields` put into its V2 `data`, `extensions` merged one level
/// deep. Read back through [`Card::from_value`], a field in `data` wins over
/// its V1 copy, so the copies at the top need no change.
pub(crate) fn changed(card: &Card, fields: Map<String, Value>) -> Card {
    let mut raw = card.to_value();
    if let Some(data) = raw.get_mut("data").and_then(Value::as_object_mut) {
        for (key, value) in fields {
            match (data.get_mut(&key), value) {
                (Some(Value::Object(held)), Value::Object(given)) if key == "extensions" => {
                    held.extend(given);
                }
                (_, value) => {
                    data.insert(key, value);
                }
            }
        }
    }
    Card::from_value(&raw)
}

/// The routes over the characters' cards.
pub fn routes(max_upload: Option<usize>) -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(list, create, delete_many))
        .routes(routes!(read, change, delete))
        .routes(routes!(rename))
        .layer(crate::api::guard::body_limit(LARGEST_PICTURE, max_upload))
}
