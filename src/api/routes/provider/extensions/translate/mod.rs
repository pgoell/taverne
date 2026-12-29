use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::{Code, Error, Failure, Json};
use crate::api::routes::chats::answer::{Asked, Rendered};
use crate::api::routes::chats::files::Seen;
use crate::api::routes::chats::now;
use crate::api::state::Shared;
use crate::extensions::translate::backend::{Backend, TranslateError, Translator};
use crate::extensions::translate::{DISPLAY_TEXT, REASONING_DISPLAY_TEXT, settings};
use crate::format::chat::Chat;
use crate::store::chats::{ChatError, Folder, Revision};
use crate::store::settings::file::Settings;

/// What the backends are reached with, kept in `secrets.json` under
/// SillyTavern's own secret names.
pub mod keys;

/// Where SillyTavern keeps a message's reasoning.
const REASONING: &str = "reasoning";

const CARD: &str = "The card's file name without `.png`.";
const CHAT: &str = "The chat's file name without `.jsonl`.";
const INDEX: &str = "The message's index, counted from 0 after the header.";

/// The translation settings, under the names SillyTavern's
/// `extension_settings.translate` gives them. An answer carries every one; a
/// change carries only the ones it changes.
#[derive(Debug, Default, Deserialize, Serialize, ToSchema)]
#[schema(as = translate::Settings)]
#[serde(deny_unknown_fields)]
pub struct Translate {
    /// Who translates: `google`, `libre` or `deepl`. SillyTavern's other
    /// providers are kept in the file and answer `bad_request` when a
    /// translation is asked for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    /// What a message is translated into.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_language: Option<String>,
    /// What the user's own text is translated into before the model sees it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub internal_language: Option<String>,
    /// What is translated without being asked: `none`, `responses`, `inputs`
    /// or `both`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_mode: Option<String>,
    /// Which DeepL API answers: `free` or `pro`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deepl_endpoint: Option<String>,
}

/// A text to translate.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = translate::Wanted)]
pub struct Wanted {
    pub text: String,
    /// The language to translate into, `target_language` when left out.
    #[serde(default)]
    pub to: Option<String>,
    /// The language the text is in, or nothing to leave it to the service.
    #[serde(default)]
    pub from: Option<String>,
}

/// A translation.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = translate::Text)]
pub struct Text {
    pub text: String,
}

/// What a message's translation is made against.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = translate::Wished)]
pub struct Wished {
    /// The revision the chat was last read at.
    pub revision: String,
    /// Whether this is the translation a new message gets on its own, which
    /// happens only when `auto_mode` asks for one and the message is a reply
    /// with no translation yet. Such a request answers `translated: false`
    /// and changes nothing when the settings do not ask for it, so every
    /// device may send it after each reply.
    #[serde(default)]
    pub auto: bool,
}

/// What a message's translation left behind.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = translate::Translated)]
pub struct Translated {
    /// The chat's revision, which the next change names: the one it already
    /// had when nothing was written.
    pub revision: String,
    /// Whether the message holds a translation now.
    pub translated: bool,
}

fn failed(error: TranslateError) -> Error {
    let code = match error {
        TranslateError::NoProvider(_) | TranslateError::Unconfigured(_) => Code::BadRequest,
        _ => Code::Upstream,
    };
    Error::new(code, error.to_string())
}

/// Translates `text` using the configured translation provider.
pub(crate) async fn translate_text(
    shared: &Shared,
    text: &str,
    to: Option<&str>,
    from: Option<&str>,
) -> Result<String, Error> {
    let (translator, held) = translator(shared)?;
    let target = to.unwrap_or(&held.target);
    translator
        .translate(text, target, from)
        .await
        .map_err(failed)
}

/// Translates user input into `internal_language` when `auto_mode` is `inputs`
/// or `both`. Returns `None` when disabled or when translation fails so the
/// user's message still goes through.
pub(crate) async fn translate_input(shared: &Shared, text: &str) -> Option<String> {
    let (translator, held) = translator(shared).ok()?;
    if !held.auto_mode.translates_inputs() {
        return None;
    }
    let target = held.internal.trim();
    if target.is_empty() {
        return None;
    }
    let from = (!held.target.trim().is_empty()).then_some(held.target.as_str());
    translator.translate(text, target, from).await.ok()
}

/// The translator the settings and the stored keys name.
fn translator(shared: &Shared) -> Result<(Translator, settings::Settings), Error> {
    let held = settings::Settings::read(&shared.settings()?);
    let backend = Backend::of(&held, &shared.secrets()?).map_err(failed)?;
    Ok((
        Translator::new(backend).with_policy(shared.outbound_policy()),
        held,
    ))
}

fn shown(shared: &Shared) -> Result<axum::Json<Map<String, Value>>, Error> {
    Ok(axum::Json(settings::view(&shared.settings()?)))
}

fn changed<T>(
    shared: &Shared,
    card: &str,
    chat: &str,
    seen: String,
    edit: impl FnOnce(&mut Chat) -> Result<T, ChatError>,
) -> Result<(T, String), Error> {
    let (answer, revision) =
        shared
            .chats()
            .change(Folder::Card(card), chat, &Revision::new(seen), now(), edit)?;
    Ok((answer, revision.to_string()))
}

/// What a message holds that a translation reads.
struct Held {
    text: String,
    reasoning: String,
    is_user: bool,
    translated: bool,
}

fn held_message(shared: &Shared, card: &str, chat: &str, index: usize) -> Result<Held, Error> {
    let held = shared.chats().read(Folder::Card(card), chat)?;
    let message = held
        .message(index)
        .ok_or_else(|| Error::from(ChatError::NoMessage(index)))?;
    let extra = |key: &str| {
        message
            .extra()
            .and_then(|extra| extra.get(key))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    Ok(Held {
        text: message.text().to_owned(),
        reasoning: extra(REASONING),
        is_user: message.speaker().is_user(),
        translated: !extra(DISPLAY_TEXT).is_empty(),
    })
}

/// Translates a text with the backend the settings name.
///
/// The answer is the text SillyTavern would write to `extra.display_text`, so
/// the same translation can be stored on a message or shown in the composer.
#[utoipa::path(
    post,
    path = "/translate",
    operation_id = "translateText",
    tag = "translate",
    request_body = Wanted,
    responses(
        (status = OK, description = "The translation.", body = Text),
        (status = BAD_REQUEST, description = "The provider has no backend here, or its key or URL is not set.", body = Failure),
        (status = BAD_GATEWAY, description = "The service turned the request down or could not be reached.", body = Failure),
    ),
)]
async fn translate(
    State(shared): State<Shared>,
    Json(wanted): Json<Wanted>,
) -> Result<Rendered<Text>, Error> {
    let (translator, held) = translator(&shared)?;
    let to = wanted.to.unwrap_or(held.target);
    let text = translator
        .translate(&wanted.text, &to, wanted.from.as_deref())
        .await
        .map_err(failed)?;
    Ok(Rendered(StatusCode::OK, Text { text }))
}

/// The translation settings, each at SillyTavern's default where
/// `settings.json` holds none.
#[utoipa::path(
    get,
    path = "/translate/settings",
    operation_id = "showTranslateSettings",
    tag = "translate",
    responses((status = OK, description = "Every setting.", body = Translate)),
)]
async fn show(State(shared): State<Shared>) -> Result<axum::Json<Map<String, Value>>, Error> {
    shown(&shared)
}

/// Changes the translation settings named, and leaves the rest.
///
/// They are kept in `settings.json` where SillyTavern keeps them, under
/// `extension_settings.translate`, so both read the same and a key taverne
/// does not know stays as it was.
#[utoipa::path(
    put,
    path = "/translate/settings",
    operation_id = "changeTranslateSettings",
    tag = "translate",
    request_body = Translate,
    responses(
        (status = OK, description = "Every setting, as it now stands.", body = Translate),
        (status = BAD_REQUEST, description = "A setting taverne does not know, or of the wrong type.", body = Failure),
    ),
)]
async fn change(
    State(shared): State<Shared>,
    Json(changed): Json<Translate>,
) -> Result<axum::Json<Map<String, Value>>, Error> {
    let changed = match serde_json::to_value(changed) {
        Ok(Value::Object(fields)) => fields,
        _ => Map::new(),
    };
    Settings::change::<_, Error>(shared.data(), |settings| {
        settings.merge_at(&settings::AT, changed);
        Ok(())
    })?;
    shown(&shared)
}

/// Translates one message of a chat and writes the translation into it.
///
/// The translation goes to `extra.display_text`, and the translation of the
/// message's reasoning to `extra.reasoning_display_text`, which is where
/// SillyTavern keeps them and reads them from, so a chat translated here
/// reads the same in SillyTavern. A message with no reasoning left loses the
/// translation of the reasoning it once had, rather than showing one that
/// belongs to text that is gone.
#[utoipa::path(
    post,
    path = "/characters/{card}/chats/{chat}/messages/{index}/translation",
    operation_id = "translateMessage",
    tag = "translate",
    params(("card" = String, Path, description = CARD), ("chat" = String, Path, description = CHAT), ("index" = usize, Path, description = INDEX)),
    request_body = Wished,
    responses(
        (status = OK, description = "The message holds its translation, or the settings asked for none.", body = Translated),
        (status = BAD_REQUEST, description = "The provider has no backend here, or its key or URL is not set.", body = Failure),
        (status = NOT_FOUND, description = "No such chat or message.", body = Failure),
        (status = CONFLICT, description = "The chat changed since that revision.", body = Failure),
        (status = BAD_GATEWAY, description = "The service turned the request down or could not be reached.", body = Failure),
    ),
)]
async fn translate_message(
    State(shared): State<Shared>,
    Path((card, chat, index)): Path<(String, String, usize)>,
    Json(wished): Json<Wished>,
) -> Result<Rendered<Translated>, Error> {
    let held = held_message(&shared, &card, &chat, index)?;
    let settings = settings::Settings::read(&shared.settings()?);
    if wished.auto && (held.translated || held.is_user || !settings.auto_mode.translates_replies())
    {
        return Ok(Rendered(
            StatusCode::OK,
            Translated {
                revision: wished.revision,
                translated: held.translated,
            },
        ));
    }
    let (translator, settings) = translator(&shared)?;
    let shown = translator
        .translate(&held.text, &settings.target, None)
        .await
        .map_err(failed)?;
    let thought = if held.reasoning.is_empty() {
        None
    } else {
        Some(
            translator
                .translate(&held.reasoning, &settings.target, None)
                .await
                .map_err(failed)?,
        )
    };
    let ((), revision) = changed(&shared, &card, &chat, wished.revision, |held| {
        if !held.set_extra_key(index, DISPLAY_TEXT, Some(Value::from(shown))) {
            return Err(ChatError::NoMessage(index));
        }
        let _ = held.set_extra_key(index, REASONING_DISPLAY_TEXT, thought.map(Value::from));
        Ok(())
    })?;
    Ok(Rendered(
        StatusCode::OK,
        Translated {
            revision,
            translated: true,
        },
    ))
}

/// Takes a message's translation out, so it shows its own text again.
#[utoipa::path(
    delete,
    path = "/characters/{card}/chats/{chat}/messages/{index}/translation",
    operation_id = "clearMessageTranslation",
    tag = "translate",
    params(("card" = String, Path, description = CARD), ("chat" = String, Path, description = CHAT), ("index" = usize, Path, description = INDEX), Seen),
    responses(
        (status = OK, description = "The message shows its own text.", body = Translated),
        (status = NOT_FOUND, description = "No such chat or message.", body = Failure),
        (status = CONFLICT, description = "The chat changed since that revision.", body = Failure),
    ),
)]
async fn clear_translation(
    State(shared): State<Shared>,
    Path((card, chat, index)): Path<(String, String, usize)>,
    Asked(seen): Asked<Seen>,
) -> Result<Rendered<Translated>, Error> {
    let ((), revision) = changed(&shared, &card, &chat, seen.revision, |held| {
        if !held.set_extra_key(index, DISPLAY_TEXT, None) {
            return Err(ChatError::NoMessage(index));
        }
        let _ = held.set_extra_key(index, REASONING_DISPLAY_TEXT, None);
        Ok(())
    })?;
    Ok(Rendered(
        StatusCode::OK,
        Translated {
            revision,
            translated: false,
        },
    ))
}

/// The routes over translation: the settings, the keys, a text and a message.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(translate))
        .routes(routes!(show, change))
        .routes(routes!(translate_message, clear_translation))
        .merge(keys::routes())
}
