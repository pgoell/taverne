//! The chat completion side of a turn: the preset it is read from, where its
//! prompt is marked for a provider that caches only what it is told to, and
//! the request that carries the built messages to the provider.

pub(in crate::api::routes::chats::reply) mod caching;
/// The selected preset: its fields, the builder's settings, the model to ask
/// and which media go with the prompt.
pub(in crate::api::routes::chats::reply) mod preset;

use std::sync::Arc;

use serde_json::{Map, Value};

use crate::api::routes::chats::reply::media::{self, LeftOut, Pending};
use crate::api::routes::chats::reply::turn::cast::Cast;
use crate::api::routes::chats::reply::turn::plan::Plan;
use crate::api::state::Shared;
use crate::extensions::script::tools::Actions;
use crate::format::chat::Chat as History;
use crate::prompt::build::chat_completion::message::Message;
use crate::prompt::build::chat_completion::request::processing::{Processed, PromptNames, process};
use crate::prompt::build::chat_completion::request::{self as outgoing, Outgoing};
use crate::prompt::build::chat_completion::settings::{Processing, Settings as Builder};
use crate::prompt::build::chat_completion::{Request as Build, build};
use crate::prompt::build::context::Kind as Generation;
use crate::prompt::build::tools::set::{Action, Tools};
use crate::prompt::injection::prompts::Prompts;
use crate::prompt::macros::context::Context;
use crate::prompt::macros::context::variables::Variables;
use crate::prompt::world_info::activation::Activated;
use crate::provider::backend::Request;
use crate::store::presets::chat_completion::Preset;
use crate::store::settings::file::Settings;
use crate::store::settings::personas::{Persona, Position};
use crate::store::settings::profiles::source::Source;
use preset::Inlining;

/// Inputs to build a chat completion turn's prompt, tools, and request.
pub(in crate::api::routes::chats::reply) struct Inputs<'a> {
    pub shared: &'a Shared,
    pub settings: &'a Settings,
    pub preset: &'a Preset,
    pub fields: &'a Map<String, Value>,
    pub builder: &'a Builder,
    pub model: &'a str,
    pub cast: &'a Cast,
    pub card: &'a str,
    pub chat_id: &'a str,
    pub prompted: &'a History,
    pub rewritten: &'a History,
    pub persona: Option<&'a Persona>,
    pub activated: Option<&'a Activated>,
    pub injections: &'a Prompts,
    pub generation: Generation<'a>,
    pub group: Option<&'a [String]>,
    pub context: &'a Context,
    pub plan: Option<&'a Plan>,
}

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
    /// Builds the chat completion prompt, tools, and outgoing request for one
    /// turn.
    pub(in crate::api::routes::chats::reply) fn build(
        inputs: Inputs<'_>,
        variables: Variables,
    ) -> (Self, Option<String>, Tools, Variables) {
        let built = build(Build {
            preset: inputs.preset,
            chat: inputs.rewritten,
            persona_at: inputs
                .persona
                .map_or(Position::Nowhere, |found| found.position),
            world_info: inputs.activated,
            injections: inputs.injections,
            settings: inputs.builder,
            kind: inputs.generation,
            group: inputs.group,
            context: inputs.context,
            variables,
            counter: &super::COUNTER,
        });
        let tools = if inputs.builder.function_calling {
            let scripted = inputs.cast.ensemble.is_none().then(|| {
                Arc::new(Actions::new(inputs.shared, inputs.card, inputs.chat_id))
                    as Arc<dyn Action>
            });
            Tools::read(inputs.settings, scripted).with_policy(inputs.shared.outbound_policy())
        } else {
            Tools::default()
        };
        let sent = Self::new(
            Built {
                model: inputs.model,
                prompt: built.messages,
                preset: inputs.preset,
                settings: inputs.builder,
                file: inputs.settings,
                tools: &tools,
                may_call: matches!(inputs.plan, Some(Plan::Append | Plan::Replace(_))),
            },
            inputs.prompted,
            Inlining::of(inputs.fields),
        );
        (sent, built.exceeded, tools, built.variables)
    }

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
        self.drop_empty();
        let messages = std::mem::take(&mut self.request.messages);
        let Processed { messages, origins } = process(messages, processing, names);
        self.request.messages = messages;
        self.origins = Some(origins);
    }

    /// Drops each message whose media were all left out and that has no text,
    /// because a provider refuses an empty message.
    fn drop_empty(&mut self) {
        let sent = |message: &crate::provider::backend::Message| {
            !message.content.is_empty()
                || !message.media.is_empty()
                || !message.tool_calls.is_empty()
        };
        let kept: Vec<bool> = self.request.messages.iter().map(sent).collect();
        let mut keep = kept.iter().copied();
        self.prompt.retain(|_| keep.next().unwrap_or(true));
        self.request.messages.retain(sent);
    }

    pub fn may_call(&self) -> bool {
        self.request.may_call && !self.request.tools.is_empty()
    }

    /// Appends one tool-call round to both `prompt` and `request.messages`,
    /// keeping `origins` aligned so `deepest_breakpoint` and `keep_sent` stay
    /// accurate across rounds.
    pub fn append_tool_round(
        &mut self,
        prompt_added: Vec<Message>,
        wire_added: Vec<crate::provider::backend::Message>,
        wire_origins: Vec<Option<usize>>,
        may_call: bool,
    ) {
        let offset = self.prompt.len();
        self.prompt.extend(prompt_added);
        self.request.messages.extend(wire_added);
        if let Some(origins) = &mut self.origins {
            origins.extend(
                wire_origins
                    .into_iter()
                    .map(|origin| origin.map(|at| offset + at)),
            );
        }
        self.request.may_call = may_call;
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
