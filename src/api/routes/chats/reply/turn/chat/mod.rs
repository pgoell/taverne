//! The chat completion side of a turn: the preset it is read from, where its
//! prompt is marked for a provider that caches only what it is told to, and
//! the request that carries the built messages to the provider.

pub(in crate::api::routes::chats::reply) mod caching;
/// The selected preset: its fields, the builder's settings, the model to ask
/// and which media go with the prompt.
pub(in crate::api::routes::chats::reply) mod preset;

use crate::api::routes::chats::reply::media::{self, LeftOut, Pending};
use crate::api::state::Shared;
use crate::format::chat::Chat as History;
use crate::prompt::build::chat_completion::message::Message;
use crate::prompt::build::chat_completion::request::processing::{Processed, PromptNames, process};
use crate::prompt::build::chat_completion::request::{self as outgoing, Outgoing};
use crate::prompt::build::chat_completion::settings::{Processing, Settings as Builder};
use crate::prompt::build::tools::set::Tools;
use crate::provider::backend::Request;
use crate::store::presets::chat_completion::Preset;
use crate::store::settings::file::Settings;
use crate::store::settings::profiles::source::Source;
use preset::Inlining;

/// A built chat completion turn, as the request is made of it.
pub(super) struct Built<'a> {
    /// The model to ask, over the one the preset names.
    pub model: &'a str,
    /// The prompt the builder made, which post-processing has yet to run over.
    pub prompt: Vec<Message>,
    pub preset: &'a Preset,
    pub settings: &'a Builder,
    /// The settings file, which says where the prompt is marked for caching.
    pub file: &'a Settings,
    /// The tools the model is told of.
    pub tools: &'a Tools,
    /// Whether the model may call them, which only a reply the chat keeps may.
    pub may_call: bool,
}

pub(in crate::api::routes::chats::reply) struct Chat {
    pub prompt: Vec<Message>,
    pub request: Request,
    /// The chat completion source the settings name, which the message keeps
    /// as `extra.api`.
    pub source: String,
    pending: Vec<Pending>,
    inlining: Inlining,
    origins: Option<Vec<Option<usize>>>,
}

impl Chat {
    pub(super) fn new(built: Built<'_>, history: &History, inlining: Inlining) -> Self {
        Self {
            request: request(&built),
            source: Source::read(built.file).map_or_else(
                |_| "openrouter".to_owned(),
                |source| source.service.slug().to_owned(),
            ),
            pending: media::pending(&built.prompt, history),
            prompt: built.prompt,
            inlining,
            origins: None,
        }
    }

    pub async fn ready(
        &mut self,
        shared: &Shared,
        processing: Processing,
        names: &PromptNames<'_>,
        left_out: &mut Vec<LeftOut>,
    ) {
        let pending = std::mem::take(&mut self.pending);
        media::attach(shared, pending, self.inlining, &mut self.request, left_out).await;
        let messages = std::mem::take(&mut self.request.messages);
        let Processed { messages, origins } = process(messages, processing, names);
        self.request.messages = messages;
        self.origins = Some(origins);
    }

    pub fn may_call(&self) -> bool {
        self.request.may_call && !self.request.tools.is_empty()
    }
}

/// The request a turn sends: the samplers and the reply length the preset
/// asks for, the tools the model may call, and the cache breakpoints the
/// settings place.
fn request(built: &Built<'_>) -> Request {
    Request {
        caching: caching::read(built.file),
        tools: built.tools.offered(),
        may_call: built.may_call,
        ..outgoing::request(&Outgoing {
            model: built.model,
            messages: &built.prompt,
            preset: built.preset,
            settings: built.settings,
            counter: &super::COUNTER,
        })
    }
}
