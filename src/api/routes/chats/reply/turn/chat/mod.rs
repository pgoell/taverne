//! The chat completion side of a turn: the preset it is read from, where its
//! prompt is marked for a provider that caches only what it is told to, and
//! the request that carries the built messages to the provider. A turn for a
//! text completion server sends none of this and carries the request only for
//! the model it names.

pub(in crate::api::routes::chats::reply) mod caching;
/// The selected preset: its fields, the builder's settings, the model to ask
/// and which media go with the prompt.
pub(in crate::api::routes::chats::reply) mod preset;

use crate::prompt::build::chat_completion::message::Message;
use crate::prompt::build::chat_completion::request::{self as outgoing, Outgoing};
use crate::prompt::build::chat_completion::settings::Settings as Builder;
use crate::prompt::build::tools::set::Tools;
use crate::provider::backend::Request;
use crate::store::presets::chat_completion::Preset;
use crate::store::settings::file::Settings;

/// A built chat completion turn, as the request is made of it.
pub(super) struct Built<'a> {
    /// The model to ask, over the one the preset names.
    pub model: &'a str,
    /// The prompt the builder made, which post-processing has yet to run over.
    pub prompt: &'a [Message],
    pub preset: &'a Preset,
    pub settings: &'a Builder,
    /// The settings file, which says where the prompt is marked for caching.
    pub file: &'a Settings,
    /// The tools the model is told of.
    pub tools: &'a Tools,
    /// Whether the model may call them, which only a reply the chat keeps may.
    pub may_call: bool,
}

/// The request a turn sends: the samplers and the reply length the preset
/// asks for, the tools the model may call, and the cache breakpoints the
/// settings place.
pub(super) fn request(built: &Built<'_>) -> Request {
    Request {
        caching: caching::read(built.file),
        tools: built.tools.offered(),
        may_call: built.may_call,
        ..outgoing::request(&Outgoing {
            model: built.model,
            messages: built.prompt,
            preset: built.preset,
            settings: built.settings,
            counter: &super::COUNTER,
        })
    }
}
