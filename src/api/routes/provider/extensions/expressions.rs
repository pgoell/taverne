//! The routes of the `expressions` extension: a character's sprites, the
//! settings SillyTavern keeps under `extension_settings.expressions`, and
//! what a chat's last message classifies as.

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::{Code, Error, Failure, Json};
use crate::api::routes::chats::reply::{Asking, Kind, generate};
use crate::api::state::Shared;
use crate::extensions::expressions::{self, LLM, Settings};
use crate::store::characters::sprites::{LARGEST_UPLOAD, Sprite as Held, Sprites};
use crate::store::settings::file::Settings as File;

const CARD: &str = "The card's file name without `.png`.";
const CHAT: &str = "The chat's file name without `.jsonl`.";
const SPRITE: &str = "The sprite's file name without its extension, such as `joy` or `joy-1`.";

/// One sprite file of a character.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = expressions::Sprite)]
pub struct Sprite {
    /// The expression it is shown for: the file name, lower case, cut at the
    /// first `-` or `.`, so that `joy`, `joy-1` and `joy.expressive` all
    /// answer for `joy`.
    pub label: String,
    /// The file's name without its extension, which names it in a route.
    pub name: String,
    /// When the file was last written, in milliseconds since the Unix epoch.
    /// A reader that asks for the sprite under this number is never shown a
    /// replaced sprite from its cache.
    pub version: u64,
}

impl Sprite {
    fn of(held: Held) -> Self {
        Self {
            label: held.label,
            name: held.name,
            version: held.version,
        }
    }
}

/// What a chat's message was classified as.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = expressions::Classified)]
pub struct Classified {
    /// The label the classifier named, or `fallback_expression` where it
    /// named none; nothing at all when no fallback is set.
    pub label: Option<String>,
}

/// Which message to classify.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[schema(as = expressions::Asked)]
#[serde(default, deny_unknown_fields)]
pub struct Asked {
    /// The message the expression is wanted for. The chat is read as if it
    /// ended there, so an older message is classified on its own story.
    /// Left out, the chat's last message is classified.
    pub index: Option<usize>,
}

/// The expression settings, under the names SillyTavern's
/// `extension_settings.expressions` gives them. An answer carries every one;
/// a change carries only the ones it changes.
#[derive(Debug, Default, Deserialize, Serialize, ToSchema)]
#[schema(as = expressions::Settings)]
#[serde(deny_unknown_fields)]
pub struct Expressions {
    /// Which classifier runs: 2 for `llm`, a quiet generation of the chat, or
    /// 99 for none. SillyTavern's `local`, `extras` and `webllm` classifiers
    /// run a model inside its own processes or in the browser, so taverne
    /// offers neither and turns a request to classify with one down.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api: Option<i64>,
    /// The instruction the classifier answers, with `{{labels}}` where the
    /// labels it may answer with go.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(rename = "llmPrompt")]
    pub llm_prompt: Option<String>,
    /// The label an answer that names none falls back to, or empty for no
    /// sprite at all.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fallback_expression: Option<String>,
    /// Labels of the user's own, besides the 28 built-in ones.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom: Option<Vec<String>>,
    /// Whether the classifier may answer only with labels the character has
    /// a sprite for.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(rename = "filterAvailable")]
    pub filter_available: Option<bool>,
    /// Whether a label with several sprites shows one of them at random.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(rename = "allowMultiple")]
    pub allow_multiple: Option<bool>,
    /// Whether that draw never shows the sprite that is already up.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(rename = "rerollIfSame")]
    pub reroll_if_same: Option<bool>,
}

fn sprites(shared: &Shared) -> Sprites {
    Sprites::new(shared.data().clone())
}

fn shown(shared: &Shared) -> Result<axum::Json<Map<String, Value>>, Error> {
    Ok(axum::Json(expressions::view(&shared.settings()?)))
}

/// Every expression sprite of a character, sorted by file name.
///
/// They are the picture files of the character's own folder,
/// `characters/<card>/`, where SillyTavern's `expressions` extension keeps
/// them. A character that was given none has none.
#[utoipa::path(
    get,
    path = "/characters/{card}/sprites",
    operation_id = "listSprites",
    tag = "expressions",
    params(("card" = String, Path, description = CARD)),
    responses(
        (status = OK, description = "The sprites.", body = Vec<Sprite>),
        (status = NOT_FOUND, description = "No such card.", body = Failure),
    ),
)]
async fn list(
    State(shared): State<Shared>,
    Path(card): Path<String>,
) -> Result<axum::Json<Vec<Sprite>>, Error> {
    let found = sprites(&shared).list(&card)?;
    Ok(axum::Json(found.into_iter().map(Sprite::of).collect()))
}

/// Keeps every picture of a zip as a sprite, as SillyTavern's sprite pack
/// upload does: each is named after the file it came from, a sprite of that
/// name is replaced, and anything in the zip that is no picture is skipped.
#[utoipa::path(
    post,
    path = "/characters/{card}/sprites",
    operation_id = "uploadSpritePack",
    tag = "expressions",
    params(("card" = String, Path, description = CARD)),
    request_body(content = Vec<u8>, content_type = "application/zip"),
    responses(
        (status = OK, description = "The sprites the zip held.", body = Vec<Sprite>),
        (status = BAD_REQUEST, description = "The body is no zip, or holds no picture.", body = Failure),
        (status = NOT_FOUND, description = "No such card.", body = Failure),
    ),
)]
async fn unpack(
    State(shared): State<Shared>,
    Path(card): Path<String>,
    body: Bytes,
) -> Result<axum::Json<Vec<Sprite>>, Error> {
    let written = sprites(&shared).unpack(&card, &body)?;
    Ok(axum::Json(written.into_iter().map(Sprite::of).collect()))
}

/// One sprite's picture, as its own media type.
#[utoipa::path(
    get,
    path = "/characters/{card}/sprites/{sprite}",
    operation_id = "readSprite",
    tag = "expressions",
    params(
        ("card" = String, Path, description = CARD),
        ("sprite" = String, Path, description = SPRITE),
    ),
    responses(
        (status = OK, description = "The picture.", body = Vec<u8>, content_type = "image/png"),
        (status = NOT_FOUND, description = "No such card or sprite.", body = Failure),
    ),
)]
async fn read(
    State(shared): State<Shared>,
    Path((card, sprite)): Path<(String, String)>,
) -> Result<impl IntoResponse, Error> {
    let held = sprites(&shared).read(&card, &sprite)?;
    Ok(([(header::CONTENT_TYPE, held.mime)], held.bytes))
}

/// Puts a picture in the character's folder as the sprite `sprite`.
///
/// The extension comes from the picture itself, and a sprite of that name
/// already there is replaced, whatever its extension was. A picture that is
/// no PNG, JPEG, GIF, WebP, AVIF or BMP is turned down, because a browser
/// would not show it or could run what it carries.
#[utoipa::path(
    put,
    path = "/characters/{card}/sprites/{sprite}",
    operation_id = "uploadSprite",
    tag = "expressions",
    params(
        ("card" = String, Path, description = CARD),
        ("sprite" = String, Path, description = SPRITE),
    ),
    request_body(content = Vec<u8>, content_type = "image/png"),
    responses(
        (status = OK, description = "The sprite as the folder now holds it.", body = Sprite),
        (status = BAD_REQUEST, description = "The body is no picture taverne shows, or is too large.", body = Failure),
        (status = NOT_FOUND, description = "No such card.", body = Failure),
    ),
)]
async fn upload(
    State(shared): State<Shared>,
    Path((card, sprite)): Path<(String, String)>,
    body: Bytes,
) -> Result<axum::Json<Sprite>, Error> {
    let written = sprites(&shared).write(&card, &sprite, &body)?;
    Ok(axum::Json(Sprite::of(written)))
}

/// Removes a sprite from the character's folder, whatever its extension.
#[utoipa::path(
    delete,
    path = "/characters/{card}/sprites/{sprite}",
    operation_id = "deleteSprite",
    tag = "expressions",
    params(
        ("card" = String, Path, description = CARD),
        ("sprite" = String, Path, description = SPRITE),
    ),
    responses(
        (status = NO_CONTENT, description = "The sprite is gone."),
        (status = NOT_FOUND, description = "No such card or sprite.", body = Failure),
    ),
)]
async fn remove(
    State(shared): State<Shared>,
    Path((card, sprite)): Path<(String, String)>,
) -> Result<StatusCode, Error> {
    sprites(&shared).delete(&card, &sprite)?;
    Ok(StatusCode::NO_CONTENT)
}

/// The expression settings, each at SillyTavern's default where
/// `settings.json` holds none.
#[utoipa::path(
    get,
    path = "/expressions/settings",
    operation_id = "showExpressionSettings",
    tag = "expressions",
    responses((status = OK, description = "Every setting.", body = Expressions)),
)]
async fn show(State(shared): State<Shared>) -> Result<axum::Json<Map<String, Value>>, Error> {
    shown(&shared)
}

/// Changes the expression settings named, and leaves the rest.
///
/// They are kept in `settings.json` where SillyTavern keeps them, so both
/// read the same.
#[utoipa::path(
    put,
    path = "/expressions/settings",
    operation_id = "changeExpressionSettings",
    tag = "expressions",
    request_body = Expressions,
    responses(
        (status = OK, description = "Every setting, as it now stands.", body = Expressions),
        (status = BAD_REQUEST, description = "A setting taverne does not know, or of the wrong type.", body = Failure),
    ),
)]
async fn change(
    State(shared): State<Shared>,
    Json(changed): Json<Expressions>,
) -> Result<axum::Json<Map<String, Value>>, Error> {
    let changed = match serde_json::to_value(changed) {
        Ok(Value::Object(fields)) => fields,
        _ => Map::new(),
    };
    File::change::<_, Error>(shared.data(), |settings| {
        expressions::change(settings, changed);
        Ok(())
    })?;
    shown(&shared)
}

/// What the chat's last message, or the message `index` names, classifies as.
///
/// The `llm` classifier runs: a quiet generation of the chat, as the reply
/// route's `kind: quiet` builds one, asked with
/// `extension_settings.expressions.llmPrompt` and the labels the character
/// has sprites for, or all 28 default labels and the user's own. The chat
/// keeps neither the question nor the answer.
#[utoipa::path(
    post,
    path = "/characters/{card}/chats/{chat}/expression",
    operation_id = "classifyExpression",
    tag = "expressions",
    params(("card" = String, Path, description = CARD), ("chat" = String, Path, description = CHAT)),
    request_body = Asked,
    responses(
        (status = OK, description = "The label the message classifies as.", body = Classified),
        (status = BAD_REQUEST, description = "No classifier taverne runs is switched on, or no model or preset is chosen.", body = Failure),
        (status = NOT_FOUND, description = "No such card, chat or preset.", body = Failure),
        (status = CONFLICT, description = "A reply to that chat is under way.", body = Failure),
    ),
)]
async fn classify(
    State(shared): State<Shared>,
    Path((card, chat)): Path<(String, String)>,
    Json(asked): Json<Asked>,
) -> Result<axum::Json<Classified>, Error> {
    let settings = Settings::read(&shared.settings()?);
    if !settings.classifies() {
        return Err(Error::new(
            Code::BadRequest,
            format!("no classifier taverne runs is switched on: set `api` to {LLM}"),
        ));
    }
    let held: Vec<String> = sprites(&shared)
        .list(&card)?
        .into_iter()
        .map(|sprite| sprite.label)
        .collect();
    let offered = settings.labels(&held);
    let mut asking = Asking::new(&card, &chat, Kind::Quiet);
    asking.instruction = settings.instruction(&offered);
    asking.upto = asked.index;
    let answered = generate(&shared, asking).await?;
    if let Some(failed) = answered.error {
        return Err(failed);
    }
    Ok(axum::Json(Classified {
        label: settings.classify(&answered.text, &offered),
    }))
}

/// The routes over the expressions extension.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(list, unpack))
        .routes(routes!(read, upload, remove))
        .routes(routes!(show, change))
        .routes(routes!(classify))
        .layer(DefaultBodyLimit::max(LARGEST_UPLOAD))
}
