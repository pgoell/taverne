use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use jiff::Timestamp;
use serde::Deserialize;
use serde_json::Value;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use super::cards::{Shown, cards};
use super::pictures::LARGEST_PICTURE;
use crate::api::error::{Error, Failure, Json};
use crate::api::state::Shared;
use crate::store::characters::Character;
use crate::store::settings::file::Settings;
use crate::store::settings::tags;

const DEFAULT_USER: &str = "User";

/// The page of a card site to import the character from.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = characters::Linked)]
pub struct Linked {
    /// A character's page on Chub, Pygmalion, RisuRealm or AI Character Cards,
    /// or a PNG or JSON card on Discord's CDN, catbox or raw GitHub.
    pub url: String,
}

/// Imports a character from a card file of any kind SillyTavern imports.
///
/// The body is a PNG card, a JSON card (V1, V2, V3 or a Pygmalion notepad
/// export), a CharX archive or a BYAF archive, told apart by what it holds.
/// A CharX archive's sprites, backgrounds and other pictures go where
/// SillyTavern files them; a BYAF archive's scenarios become chats, spoken in
/// by the persona the settings name, and its other pictures and backgrounds
/// are kept. The card's tags join the tag list and are given to it. An
/// archive that unpacks outside its folder or past 256 MB is refused.
#[utoipa::path(
    post,
    path = "/characters/import",
    operation_id = "importCharacter",
    tag = "characters",
    request_body(content = Vec<u8>, content_type = "application/octet-stream"),
    responses(
        (status = CREATED, description = "The new character.", body = Shown),
        (status = BAD_REQUEST, description = "The body is no card file taverne imports.", body = Failure),
    ),
)]
async fn import(
    State(shared): State<Shared>,
    body: Bytes,
) -> Result<(StatusCode, axum::Json<Shown>), Error> {
    let shown = tokio::task::spawn_blocking(move || imported(&shared, &body)).await??;
    Ok((StatusCode::CREATED, axum::Json(shown)))
}

fn imported(shared: &Shared, file: &[u8]) -> Result<Shown, Error> {
    let made = cards(shared).import_file(file, &user(shared))?;
    add_tags(shared, &made);
    Ok(Shown::of(&made))
}

/// Imports a character from its page on a card site.
///
/// Only the sites SillyTavern imports from are asked, over HTTPS, and every
/// redirect or picture link they answer with must lead to one of them too.
#[utoipa::path(
    post,
    path = "/characters/import-url",
    operation_id = "importCharacterUrl",
    tag = "characters",
    request_body = Linked,
    responses(
        (status = CREATED, description = "The new character.", body = Shown),
        (status = BAD_REQUEST, description = "The URL is on no site taverne fetches from, or names no character.", body = Failure),
        (status = BAD_GATEWAY, description = "The site failed or answered with no card.", body = Failure),
    ),
)]
async fn import_url(
    State(shared): State<Shared>,
    Json(linked): Json<Linked>,
) -> Result<(StatusCode, axum::Json<Shown>), Error> {
    let file = shared.sites().card(&linked.url).await?;
    let shown = tokio::task::spawn_blocking(move || imported(&shared, &file)).await??;
    Ok((StatusCode::CREATED, axum::Json(shown)))
}

/// Copies a character's PNG under a new file name, as SillyTavern does.
///
/// A file name that ends in `_<number>` gets the next number, any other one
/// `_1`, counting up past the names taken. The chats stay with the original.
#[utoipa::path(
    post,
    path = "/characters/{card}/duplicate",
    operation_id = "duplicateCharacter",
    tag = "characters",
    params(("card" = String, Path, description = "The card's file name without `.png`.")),
    responses(
        (status = CREATED, description = "The copy.", body = Shown),
        (status = NOT_FOUND, description = "No such card.", body = Failure),
    ),
)]
async fn duplicate(
    State(shared): State<Shared>,
    Path(card): Path<String>,
) -> Result<(StatusCode, axum::Json<Shown>), Error> {
    let made = cards(&shared).duplicate(&card)?;
    Ok((StatusCode::CREATED, axum::Json(Shown::of(&made))))
}

/// Saves the lorebook a card embeds as a lorebook and links the card to it.
///
/// The lorebook is named after the embedded book's `name`, else
/// `<character>'s Lorebook`. If the name is taken, the first free name among
/// `<name> (1)`, `<name> (2)` and so on is used. Existing lorebooks stay intact.
/// The embedded book must have an `entries` array or object.
#[utoipa::path(
    post,
    path = "/characters/{card}/world",
    operation_id = "saveCharacterWorld",
    tag = "characters",
    params(("card" = String, Path, description = "The card's file name without `.png`.")),
    responses(
        (status = OK, description = "The card, linked to the lorebook by `data.extensions.world`.", body = Shown),
        (status = BAD_REQUEST, description = "The card embeds no lorebook, or its `entries` field is missing or is neither an array nor an object.", body = Failure),
        (status = NOT_FOUND, description = "No such card.", body = Failure),
    ),
)]
async fn world(
    State(shared): State<Shared>,
    Path(card): Path<String>,
) -> Result<axum::Json<Shown>, Error> {
    Ok(axum::Json(Shown::of(&cards(&shared).import_world(&card)?)))
}

/// Puts the card's tags into the tag list, making the ones it lacks, and
/// gives them to the new character, as SillyTavern's `importTags` does with
/// its tag import set to all. The character is written by then, so a data
/// folder without readable settings keeps the card untagged rather than
/// failing an import that has already happened.
fn add_tags(shared: &Shared, made: &Character) {
    let names: Vec<&str> = made
        .card
        .tags
        .iter()
        .map(|name| name.trim())
        .filter(|name| !name.is_empty())
        .collect();
    if names.is_empty() || !shared.data().settings().is_file() {
        return;
    }
    let key = vec![tags::character_key(&made.stem)];
    let now = Timestamp::now().as_millisecond();
    let tagged = Settings::change::<_, Error>(shared.data(), |settings| {
        for name in &names {
            let tag = tags::create(settings, name, now);
            tags::assign(settings, &tag.id, &key);
        }
        Ok(())
    });
    if let Err(failed) = tagged {
        tracing::warn!(stem = made.stem, %failed, "the imported card's tags were not added");
    }
}

fn user(shared: &Shared) -> String {
    shared
        .settings()
        .ok()
        .and_then(|settings| {
            settings
                .at(&["username"])
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| DEFAULT_USER.to_owned())
}

/// The routes that import, copy and unpack characters.
pub fn routes(max_upload: Option<usize>) -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(import))
        .routes(routes!(import_url))
        .routes(routes!(duplicate))
        .routes(routes!(world))
        .layer(crate::api::guard::body_limit(LARGEST_PICTURE, max_upload))
}
