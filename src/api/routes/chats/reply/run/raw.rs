//! A generation with no chat behind it: the prompt the caller gives, the
//! samplers of the selected preset, and nothing written anywhere.
//!
//! SillyTavern's `createRawPrompt` in `public/script.js` builds the same
//! request for a chat completion API: the prompt as the user's message, the
//! system prompt as a message in front of it, and the prefill as an assistant
//! message at the end. Its instruct-mode arguments shape a text completion
//! prompt alone, so a chat completion goes without them, as it does there.

use futures_util::StreamExt;
use tokio::sync::mpsc;

use crate::api::error::Error;
use crate::api::routes::chats::reply::preset::{builder_settings, model_of, preset_fields};
use crate::api::routes::chats::reply::turn::COUNTER;
use crate::api::state::Shared;
use crate::prompt::build::chat_completion::message::{Message, Role, Source};
use crate::prompt::build::chat_completion::request::{Outgoing, request};
use crate::provider::backend::{Backend, Event, Request};
use crate::provider::error::ProviderError;
use crate::provider::openrouter::client::{Client, KEY_VAR};
use crate::store::presets::chat_completion::Preset;
use crate::store::settings::secrets::Service;

/// What a bare generation is asked with.
#[derive(Default)]
pub(crate) struct Bare {
    /// The prompt, which goes as the user's message.
    pub prompt: String,
    /// The system prompt that goes in front of it, when there is one.
    pub system: String,
    /// The assistant message that goes last, which the model carries on from.
    pub prefill: String,
    /// The model to ask, over the one the settings and the preset name.
    pub model: Option<String>,
    /// The tokens the reply may run to, over the preset's.
    pub length: Option<u32>,
    /// The stop strings this one request carries, besides the preset's.
    pub stop: Vec<String>,
}

/// What a bare generation sent back.
#[derive(Default)]
pub(crate) struct Bared {
    pub text: String,
    /// The model's own reasoning, which it sends apart from the text.
    pub reasoning: String,
}

/// One piece of a bare generation, as it arrives.
pub(crate) struct Delta {
    pub text: String,
    /// Whether it belongs to the model's reasoning rather than its text.
    pub reasoning: bool,
}

/// Asks for `asked` and answers what arrived, sending each piece into `out`
/// as it comes so that a caller can pass it on.
///
/// A provider that turns the request down is an error; one that fails partway
/// ends the stream, and what arrived before it is answered, as a reply to a
/// chat keeps what arrived.
pub(crate) async fn bare(
    shared: &Shared,
    asked: Bare,
    out: Option<mpsc::Sender<Delta>>,
) -> Result<Bared, Error> {
    let lines = vec![
        (Role::System, asked.system, Source::QuietPrompt),
        (Role::User, asked.prompt, Source::QuietPrompt),
        (Role::Assistant, asked.prefill, Source::AssistantPrefill),
    ];
    let (client, mut request) = connected(shared, asked.model, lines)?;
    if let Some(length) = asked.length {
        request.sampling.max_tokens = Some(length);
    }
    request.sampling.stop.extend(asked.stop);
    let mut events = client.reply(&request).await?;
    let mut bared = Bared::default();
    while let Some(event) = events.next().await {
        let Ok(event) = event else { break };
        match event {
            Event::Text(text) => {
                told(out.as_ref(), &text, false).await;
                bared.text.push_str(&text);
            }
            Event::Reasoning(text) => {
                told(out.as_ref(), &text, true).await;
                bared.reasoning.push_str(&text);
            }
            Event::Finish(_) | Event::Usage(_) | Event::ToolCalls(_) => (),
        }
    }
    Ok(bared)
}

/// The client and the request for `lines`, each a role, its text and what it
/// is for, on the connection a chat replies through: the OpenRouter key, the
/// model `asked` or else the one the settings and the selected preset name,
/// and that preset's samplers. A line of blank text is left out.
pub(crate) fn connected(
    shared: &Shared,
    asked: Option<String>,
    lines: Vec<(Role, String, Source)>,
) -> Result<(Client, Request), Error> {
    let (key, _source) = shared
        .key(Service::OpenRouter)?
        .ok_or_else(|| ProviderError::NoKey {
            var: KEY_VAR.to_owned(),
        })?;
    let settings = shared.settings()?;
    let fields = preset_fields(shared, &settings)?;
    let preset = Preset::from_fields(&fields);
    let builder = builder_settings(&preset, &settings);
    let model = model_of(asked, &settings, &fields).ok_or(ProviderError::NoModel)?;
    let prompt: Vec<Message> = lines
        .into_iter()
        .filter(|(_, text, _)| !text.trim().is_empty())
        .map(|(role, text, source)| {
            Message::new(role, text.trim().to_owned(), source, &COUNTER, &model)
        })
        .collect();
    let request = request(&Outgoing {
        model: &model,
        messages: &prompt,
        preset: &preset,
        settings: &builder,
        counter: &COUNTER,
    });
    Ok((Client::new(key, shared.models()), request))
}

async fn told(out: Option<&mpsc::Sender<Delta>>, text: &str, reasoning: bool) {
    if let Some(out) = out {
        let _gone = out
            .send(Delta {
                text: text.to_owned(),
                reasoning,
            })
            .await;
    }
}
