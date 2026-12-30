//! Drawing one picture into a chat, as SillyTavern's `generatePicture` and
//! `sendMessage` do it: the mode's prompt, the OpenRouter request, the file in
//! the attachment store and the message that carries it; or, for
//! `background`, the chat's background.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use super::macros;
use super::subject::{self, Subject};
use crate::api::error::{Code, Error, Failure, Json};
use crate::api::routes::chats::answer::Rendered;
use crate::api::routes::chats::{metadata, now};
use crate::api::state::Shared;
use crate::extensions::sd::mode::Mode;
use crate::extensions::sd::prompt::Prompts;
use crate::extensions::sd::settings::{self as held, Drawing, MESSAGE_KEY};
use crate::format::chat::{MediaKind, NewMessage, Speaker};
use crate::provider::chat::openrouter::client::KEY_VAR;
use crate::provider::chat::openrouter::images::{Images, aspect_ratio};
use crate::provider::error::ProviderError;
use crate::store::characters::Characters;
use crate::store::data_dir::attachments::{self, Attachments};
use crate::store::pictures::{Album, Pictures};
use crate::store::settings::secrets::Service;

const CARD: &str = "The card's file name without `.png`.";
const CHAT: &str = "The chat's file name without `.jsonl`.";

/// `MEDIA_SOURCE.GENERATED` of SillyTavern's `public/scripts/constants.js`.
const GENERATED: &str = "generated";

/// `MEDIA_DISPLAY.GALLERY` of the same file, which is how SillyTavern shows a
/// generated picture.
const GALLERY: &str = "gallery";

/// What a picture is of, by the trigger word SillyTavern's `/sd` takes.
#[derive(Clone, Copy, Debug, Deserialize, ToSchema)]
#[schema(as = sd::Mode)]
#[serde(rename_all = "snake_case")]
pub enum Wanted {
    /// `text` is the prompt, which no model writes.
    Free,
    /// The character, head to foot.
    You,
    /// The character's face.
    Face,
    /// The user's persona.
    Me,
    /// The story so far.
    Scene,
    /// What the last message describes.
    Last,
    /// The last message's own text as the prompt, which no model writes.
    RawLast,
    /// The character's surroundings, which becomes the chat's background
    /// instead of a message.
    Background,
}

impl Wanted {
    fn mode(self) -> Mode {
        match self {
            Self::Free => Mode::Free,
            Self::You => Mode::Character,
            Self::Face => Mode::Face,
            Self::Me => Mode::User,
            Self::Scene => Mode::Scenario,
            Self::Last => Mode::Now,
            Self::RawLast => Mode::RawLast,
            Self::Background => Mode::Background,
        }
    }
}

/// A picture to draw.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = sd::Asked)]
pub struct Asked {
    pub mode: Wanted,
    /// The prompt, for `free`; the message to draw, for `raw_last`. Every
    /// other mode has the model write the prompt and ignores it.
    #[serde(default)]
    pub text: String,
}

/// The picture that was drawn.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = sd::Drawn)]
pub struct Drawn {
    /// The prompt the picture is of, which the message carries as its
    /// `title`, as SillyTavern's own does.
    pub prompt: String,
    /// That prompt with the prefixes round it, which is what was sent.
    pub sent: String,
    /// What was asked to be kept out. OpenRouter's image generation takes no
    /// negative prompt, so it is kept beside the picture rather than sent.
    pub negative: String,
    /// Where the picture is served: `/api` and this is the file.
    pub url: String,
    /// The chat's revision now.
    pub revision: String,
    /// The index of the message it went into, nothing for a background.
    pub index: Option<usize>,
    /// The message as the chat file now holds it, nothing for a background.
    #[schema(value_type = Option<Object>)]
    pub message: Option<Value>,
    /// The background file the chat now shows, for `background`.
    pub background: Option<String>,
}

/// Draws a picture for the chat and puts it in.
///
/// Except for `free` and `raw_last`, the prompt is written by the model: a
/// quiet generation with the mode's template from
/// `extension_settings.sd.prompts`, run aside: it leaves the chat's reply
/// slot free and keeps nothing, so a reply can run while a picture is drawn.
/// The settings' prefix, the character's own prefix and the negative prompt are
/// then applied as SillyTavern applies them.
///
/// The picture is saved under `user/images/<card>/` and added to the chat as a
/// message from the character, carrying it in `extra.media[0]` with the prompt
/// as its `title`, in SillyTavern's own shape. A `background` picture goes into
/// the backgrounds folder and the chat is shown on it instead.
///
/// Drawing is slow: the request answers once the picture is in the chat.
#[utoipa::path(
    post,
    path = "/characters/{card}/chats/{chat}/image",
    operation_id = "drawImage",
    tag = "images",
    params(("card" = String, Path, description = CARD), ("chat" = String, Path, description = CHAT)),
    request_body = Asked,
    responses(
        (status = CREATED, description = "The picture, and the message it went into.", body = Drawn),
        (status = BAD_REQUEST, description = "No OpenRouter key or no image model is chosen, a free prompt is empty, the chat has no message to draw, or the model wrote no prompt.", body = Failure),
        (status = NOT_FOUND, description = "No such card or chat.", body = Failure),
        (status = BAD_GATEWAY, description = "The provider failed.", body = Failure),
    ),
)]
async fn draw(
    State(shared): State<Shared>,
    Path((card, chat)): Path<(String, String)>,
    Json(asked): Json<Asked>,
) -> Result<Rendered<Drawn>, Error> {
    Ok(Rendered(
        StatusCode::CREATED,
        drawn(&shared, &card, &chat, asked.mode.mode(), &asked.text).await?,
    ))
}

/// The picture [`draw`] draws, for the route and for `/imagine`, which draws
/// the same way a request does.
pub(crate) async fn drawn(
    shared: &Shared,
    card: &str,
    chat: &str,
    mode: Mode,
    text: &str,
) -> Result<Drawn, Error> {
    let settings = shared.settings()?;
    let drawing = Drawing::read(&settings);
    if drawing.model.is_empty() {
        return Err(Error::new(
            Code::BadRequest,
            "no image model is chosen: pick one in the image settings",
        ));
    }
    let character = Characters::new(shared.data().clone()).read(card)?;
    let opened = shared.chats().open(card, chat)?.chat;
    let at = macros::Where {
        card: &character.card,
        chat: &opened,
        chat_id: chat,
        model: &drawing.model,
    };
    let Subject {
        text: subject,
        negative,
    } = subject::of(shared, mode, text, card, &at, &drawing).await?;
    let prefixes = held::prefixes(&settings, mode, card);
    let built = Prompts::build(&subject, &prefixes, &negative);
    let [subject, positive, negative] =
        macros::resolved(shared, &at, [&subject, &built.positive, &built.negative])?;
    let prompts = Prompts { positive, negative };
    let (key, _) = shared
        .key(Service::OpenRouter)?
        .ok_or_else(|| ProviderError::NoKey {
            var: KEY_VAR.to_owned(),
        })?;
    let ratio = aspect_ratio(drawing.width, drawing.height);
    let bytes = Images::new(key, shared.models())
        .with_policy(shared.outbound_policy())
        .generate(&drawing.model, &prompts.positive, ratio)
        .await?
        .bytes;
    let drew = Drew {
        subject: &subject,
        prompts: &prompts,
        bytes: &bytes,
        mode,
    };
    if matches!(mode, Mode::Background) {
        return behind(shared, card, chat, &drew);
    }
    kept(shared, card, chat, character.card.chat_name(), &drew)
}

/// One finished picture and what it was drawn from.
struct Drew<'a> {
    /// The prompt the picture is of, before the prefixes.
    subject: &'a str,
    prompts: &'a Prompts,
    bytes: &'a [u8],
    mode: Mode,
}

impl Drew<'_> {
    /// The answer, with what the caller worked out about where it went.
    fn answer(&self, where_: Where) -> Drawn {
        Drawn {
            prompt: self.subject.to_owned(),
            sent: self.prompts.positive.clone(),
            negative: self.prompts.negative.clone(),
            url: where_.url,
            revision: where_.revision,
            index: where_.index,
            message: where_.message,
            background: where_.background,
        }
    }
}

/// Where a finished picture went.
struct Where {
    url: String,
    revision: String,
    index: Option<usize>,
    message: Option<Value>,
    background: Option<String>,
}

/// Keeps the picture as the chat's background and shows the chat on it.
///
/// The file is named by what its bytes are, as [`Attachments::add_media`]
/// names the one a message carries: a background served under `.png` that
/// holds a JPEG is a picture no reader can place by its name.
fn behind(shared: &Shared, card: &str, chat: &str, drew: &Drew<'_>) -> Result<Drawn, Error> {
    let extension = match attachments::sniff(drew.bytes) {
        Some((MediaKind::Image, extension)) => extension,
        _ => {
            return Err(Error::new(
                Code::Upstream,
                "the model answered with something that is no picture",
            ));
        }
    };
    let name = format!("{}.{extension}", now().unix_millis());
    let stored =
        Pictures::new(shared.data().clone()).write(Album::Backgrounds, &name, drew.bytes)?;
    metadata::show_on(shared, card, chat, Some(&stored))?;
    let revision = shared.chats().open(card, chat)?.revision;
    Ok(drew.answer(Where {
        url: format!("/backgrounds/{stored}"),
        revision: revision.to_string(),
        index: None,
        message: None,
        background: Some(stored),
    }))
}

/// Saves the picture in the attachment store and adds the message that
/// carries it.
fn kept(
    shared: &Shared,
    card: &str,
    chat: &str,
    name: &str,
    drew: &Drew<'_>,
) -> Result<Drawn, Error> {
    let when = now();
    let media =
        Attachments::new(shared.data().clone()).add_media(card, drew.bytes, when.unix_millis())?;
    let settings = shared.settings()?;
    let text = filled(
        &held::template(&settings, MESSAGE_KEY),
        name,
        drew.subject,
        &drew.prompts.positive,
    );
    let mut message = NewMessage::new(Speaker::Character(name.to_owned()), text, when);
    message.extra = extra(&media.url, media.kind, drew);
    let revision = shared.chats().open(card, chat)?.revision;
    let ((index, line), saved) = shared.chats().change(card, chat, &revision, when, |held| {
        let index = held.append(message);
        Ok((index, held.lines()[index].clone()))
    })?;
    Ok(drew.answer(Where {
        url: media.url,
        revision: saved.to_string(),
        index: Some(index),
        message: Some(line),
        background: None,
    }))
}

/// `extra` as SillyTavern's `sendMessage` writes it: the picture in `media`
/// with the prompt it is of as its `title`, the mode as its `generation_type`
/// and `source: "generated"`, shown as a gallery, and `inline_image: false` so
/// the picture is not sent back to the model with the next prompt.
///
/// These keys are written here rather than through
/// [`crate::format::chat::Attachments`], which writes the `url` and `type` an
/// upload needs and nothing else; reading them back goes through it as usual.
fn extra(url: &str, kind: MediaKind, drew: &Drew<'_>) -> Map<String, Value> {
    let entry = json!({
        "url": url,
        "type": kind.as_str(),
        "title": drew.subject,
        "generation_type": drew.mode.number(),
        "negative": drew.prompts.negative,
        "source": GENERATED,
    });
    let fields = json!({
        "media": [entry],
        "media_display": GALLERY,
        "media_index": 0,
        "inline_image": false,
    });
    match fields {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

/// `template` with the macros SillyTavern's `sendMessage` passes it:
/// `{{char}}`, `{{prompt}}` and `{{prefixedPrompt}}`. The other macros are
/// not resolved, because the template is written for these three.
fn filled(template: &str, character: &str, prompt: &str, prefixed: &str) -> String {
    template
        .replace("{{char}}", character)
        .replace("{{prefixedPrompt}}", prefixed)
        .replace("{{prompt}}", prompt)
}

/// The route over drawing a picture.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new().routes(routes!(draw))
}
