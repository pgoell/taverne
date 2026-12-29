//! Captioning: what an uploaded picture holds, told by a model that can see
//! it, for the model that answers the chat and cannot.
//!
//! Follows SillyTavern's `caption` extension
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/caption/index.js>)
//! and the one request its `/api/openai/caption-image` makes for the
//! `multimodal` source: one user message of the prompt and the picture.

use axum::extract::State;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::{Code, Error, Failure, Json};
use crate::api::state::Shared;
use crate::extensions::caption;
use crate::prompt::build::context::Inputs;
use crate::prompt::macros::context::{Clock, Context};
use crate::prompt::macros::engine::evaluate;
use crate::provider::backend::{Backend, Detail, Event, Medium, Message, Request, Role};
use crate::provider::chat::connect::Client;
use crate::store::characters::Characters;
use crate::store::data_dir::attachments::Attachments;
use crate::store::settings::file::Settings as File;
use crate::store::settings::personas;

/// What the caption of a picture is asked for.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = caption::Asked)]
#[serde(deny_unknown_fields)]
pub struct Asked {
    /// The picture, at the URL its upload answered with, under
    /// `/user/images/`. A URL this server keeps no attachment at names
    /// nothing.
    pub url: String,
    /// What to ask the model about the picture, instead of the settings'
    /// `prompt`. Its macros are resolved.
    #[serde(default)]
    pub prompt: Option<String>,
    /// The character the picture is sent to, whose card `{{char}}` and its
    /// siblings in the template read. Left out, they resolve to nothing.
    #[serde(default)]
    pub card: Option<String>,
}

/// A caption, and the message it goes into.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = caption::Captioned)]
pub struct Captioned {
    /// What the model said the picture holds.
    pub caption: String,
    /// The message to send with the picture: the settings' `template` with the
    /// caption in it and its macros resolved.
    pub text: String,
}

/// The captioning settings, under the names SillyTavern's
/// `extension_settings.caption` gives them. An answer carries every one; a
/// change carries only the ones it changes.
#[derive(Debug, Default, Deserialize, Serialize, ToSchema)]
#[schema(as = caption::Settings)]
#[serde(deny_unknown_fields)]
pub struct Captioning {
    /// Where the caption comes from. SillyTavern's `local`, `extras` and
    /// `horde` run a model in its own server, so taverne offers `multimodal`
    /// alone and reads this only to leave a SillyTavern setup as it was.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Which service the multimodal model is on, as SillyTavern names it.
    /// taverne always asks the connected provider and reads this only to
    /// leave a SillyTavern setup as it was.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub multimodal_api: Option<String>,
    /// The connected provider's model that looks at the picture, as
    /// `PUT /api/connection` names the provider. It must take `image` input,
    /// which `GET /api/models` says of each.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub multimodal_model: Option<String>,
    /// What the model is asked about a picture.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    /// The message the caption goes into, at `{{caption}}`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    /// Whether a picture is captioned as soon as it is attached.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_mode: Option<bool>,
    /// Whether the message is put up for editing before it is sent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refine_mode: Option<bool>,
    /// Whether the prompt is asked for each time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt_ask: Option<bool>,
    /// Whether the picture is shown in the chat beside its caption.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_in_chat: Option<bool>,
}

fn shown(shared: &Shared) -> Result<axum::Json<Map<String, Value>>, Error> {
    Ok(axum::Json(caption::view(&shared.settings()?)))
}

/// The captioning settings, each at SillyTavern's default where
/// `settings.json` holds none.
#[utoipa::path(
    get,
    path = "/caption/settings",
    operation_id = "showCaptionSettings",
    tag = "caption",
    responses((status = OK, description = "Every setting.", body = Captioning)),
)]
async fn show(State(shared): State<Shared>) -> Result<axum::Json<Map<String, Value>>, Error> {
    shown(&shared)
}

/// Changes the captioning settings named, and leaves the rest.
///
/// They are kept in `settings.json` where SillyTavern keeps them, so both
/// read the same.
#[utoipa::path(
    put,
    path = "/caption/settings",
    operation_id = "changeCaptionSettings",
    tag = "caption",
    request_body = Captioning,
    responses(
        (status = OK, description = "Every setting, as it now stands.", body = Captioning),
        (status = BAD_REQUEST, description = "A setting taverne does not know, or of the wrong type.", body = Failure),
    ),
)]
async fn change(
    State(shared): State<Shared>,
    Json(changed): Json<Captioning>,
) -> Result<axum::Json<Map<String, Value>>, Error> {
    let changed = match serde_json::to_value(changed) {
        Ok(Value::Object(fields)) => fields,
        _ => Map::new(),
    };
    File::change::<_, Error>(shared.data(), |settings| {
        settings.merge_at(&caption::AT, changed);
        Ok(())
    })?;
    shown(&shared)
}

/// Captions an uploaded image at `url` using the configured multimodal model.
pub(crate) async fn caption_url(
    shared: &Shared,
    url: &str,
    prompt: Option<&str>,
    card: Option<&str>,
) -> Result<Captioned, Error> {
    let asked = Asked {
        url: url.to_owned(),
        prompt: prompt.map(str::to_owned),
        card: card.map(str::to_owned),
    };
    caption(State(shared.clone()), Json(asked))
        .await
        .map(|axum::Json(captioned)| captioned)
}

/// Asks a model what an uploaded picture holds.
///
/// The picture goes to `multimodal_model` on the connected provider as one
/// user message of the prompt and the picture itself, which is how SillyTavern's
/// `caption-image` endpoint sends it. The answer carries the caption and the
/// message the caption makes, so the caller sends that message with the
/// picture attached.
#[utoipa::path(
    post,
    path = "/caption",
    operation_id = "captionPicture",
    tag = "caption",
    request_body = Asked,
    responses(
        (status = OK, description = "What the picture holds, and the message for it.", body = Captioned),
        (status = BAD_REQUEST, description = "No key or no model set, a URL this server keeps no picture at, or a model that takes no picture.", body = Failure),
        (status = BAD_GATEWAY, description = "The provider turned the request down or answered nothing.", body = Failure),
    ),
)]
async fn caption(
    State(shared): State<Shared>,
    Json(asked): Json<Asked>,
) -> Result<axum::Json<Captioned>, Error> {
    let settings = shared.settings()?;
    let reading = caption::Settings::read(&settings);
    if reading.model.is_empty() {
        return Err(Error::new(
            Code::BadRequest,
            "no captioning model is set: pick one in the captioning settings",
        ));
    }
    let picture = Attachments::new(shared.data().clone()).read(&asked.url)?;
    if !picture.mime.starts_with("image/") {
        return Err(Error::new(
            Code::BadRequest,
            format!("{:?} is a {} and no picture", asked.url, picture.mime),
        ));
    }
    if !shared.inputs(&reading.model).await?.image {
        return Err(Error::new(
            Code::BadRequest,
            format!(
                "{} takes no picture: pick a captioning model whose input modalities list `image`",
                reading.model
            ),
        ));
    }
    let client = shared.connect(&settings)?.client;
    let mut context = macros(&shared, &settings, asked.card.as_deref())?;
    let mut variables = Inputs {
        card: None,
        persona: None,
        chat: None,
        chat_id: "",
        clock: Clock::default(),
        random_seed: 0,
        model: &reading.model,
        input: "",
    }
    .variables(settings.variables());
    let prompt = evaluate(
        asked.prompt.as_deref().unwrap_or(&reading.prompt),
        &context,
        &mut variables,
    );
    let data = STANDARD.encode(&picture.bytes);
    let request = Request::new(
        &reading.model,
        vec![Message {
            media: vec![Medium::Image {
                url: format!("data:{};base64,{data}", picture.mime),
                detail: Detail::Auto,
            }],
            ..Message::text(Role::User, prompt)
        }],
    );
    let said = spoken(&client, &request).await?;
    let caption = said.trim();
    if caption.is_empty() {
        return Err(Error::new(
            Code::Upstream,
            format!("{} said nothing about the picture", reading.model),
        ));
    }
    context.model = reading.model.clone();
    Ok(axum::Json(Captioned {
        text: caption::message(&reading.template, caption, &context, &mut variables),
        caption: caption.to_owned(),
    }))
}

/// The macro context the prompt and the template are resolved with: the
/// persona a new message is written under for `{{user}}`, and `card` for
/// `{{char}}` and the card's own fields. A caption is asked for before the
/// message is sent, so there is no chat to read and no persona locked to one.
fn macros(shared: &Shared, settings: &File, card: Option<&str>) -> Result<Context, Error> {
    let found = card
        .map(|card| Characters::new(shared.data().clone()).read(card))
        .transpose()?;
    let persona = personas::default(settings).or_else(|| personas::active(settings));
    Ok(Context {
        rules: settings.macro_rules(),
        user: personas::user_name(shared.data())?,
        ..Inputs {
            card: found.as_ref().map(|found| &found.card),
            persona: persona.as_ref(),
            chat: None,
            chat_id: "",
            clock: Clock::default(),
            random_seed: 0,
            model: "",
            input: "",
        }
        .context()
    })
}

/// The whole of what the model says, read off the reply as it streams.
async fn spoken(client: &Client, request: &Request) -> Result<String, Error> {
    let mut events = client.reply(request).await?;
    let mut said = String::new();
    while let Some(event) = events.next().await {
        if let Event::Text(piece) = event? {
            said.push_str(&piece);
        }
    }
    Ok(said)
}

/// The routes over captioning: the settings, and one caption.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(show, change))
        .routes(routes!(caption))
}
