use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use futures_util::Stream;

use crate::provider::error::ProviderError;

/// Who a message comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
    Assistant,
}

/// One message of the prompt.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Message {
    pub role: Role,
    pub content: String,
    /// Who speaks it, which the chat completion API takes apart from the
    /// role.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl Message {
    /// A message with no name.
    pub fn new(role: Role, content: impl Into<String>) -> Self {
        Self {
            role,
            content: content.into(),
            name: None,
        }
    }
}

/// The sampler settings a preset holds. A setting left `None` is not sent, so
/// the model's own default stands.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct Sampling {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top_p: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top_k: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_p: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top_a: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repetition_penalty: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frequency_penalty: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub presence_penalty: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub stop: Vec<String>,
}

/// How much thought the model spends before it answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    /// No thought at all, for a model that would otherwise think.
    None,
    Low,
    Medium,
    High,
}

/// What a request asks of the model's reasoning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reasoning {
    /// Whether the reasoning comes back with the reply.
    pub include: bool,
    /// `None` leaves the effort to the model.
    pub effort: Option<Effort>,
}

/// How long a reply the model aims for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Verbosity {
    Low,
    Medium,
    High,
}

/// Which upstream providers serve the request, and in which order. The default
/// names none and lets the provider fall back as it sees fit.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Routing {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<String>,
    pub allow_fallbacks: bool,
}

impl Default for Routing {
    fn default() -> Self {
        Self {
            order: Vec::new(),
            allow_fallbacks: true,
        }
    }
}

impl Routing {
    pub(crate) fn is_default(&self) -> bool {
        self.order.is_empty() && self.allow_fallbacks
    }
}

/// A reply to ask for.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub model: String,
    pub messages: Vec<Message>,
    pub sampling: Sampling,
    /// `None` sends nothing about reasoning, so the model's own default
    /// stands.
    pub reasoning: Option<Reasoning>,
    pub routing: Routing,
    /// Token id to bias, added to the token's logit before sampling.
    pub logit_bias: BTreeMap<u32, f64>,
    /// `None` leaves the length to the model.
    pub verbosity: Option<Verbosity>,
    /// Whether the provider searches the web and hands the model what it
    /// found.
    pub web_search: bool,
    /// Whether the provider cuts the middle out of a prompt too long for the
    /// model, rather than refusing it. `None` leaves it to the provider.
    pub middle_out: Option<bool>,
}

impl Request {
    pub fn new(model: impl Into<String>, messages: Vec<Message>) -> Self {
        Self {
            model: model.into(),
            messages,
            sampling: Sampling::default(),
            reasoning: None,
            routing: Routing::default(),
            logit_bias: BTreeMap::new(),
            verbosity: None,
            web_search: false,
            middle_out: None,
        }
    }
}

/// Why a reply ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Finish {
    Stop,
    Length,
    Refused,
    Other(String),
}

/// A piece of a reply as it arrives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// Text for the person to read.
    Text(String),
    /// The model's reasoning, which belongs apart from the text.
    Reasoning(String),
    Finish(Finish),
}

/// The events of one reply. Dropping it stops the request, so a caller stops a
/// reply by dropping the stream it reads.
pub struct Events(Pin<Box<dyn Stream<Item = Result<Event, ProviderError>> + Send>>);

impl Events {
    pub(crate) fn new(
        events: impl Stream<Item = Result<Event, ProviderError>> + Send + 'static,
    ) -> Self {
        Self(Box::pin(events))
    }
}

impl Stream for Events {
    type Item = Result<Event, ProviderError>;

    fn poll_next(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.0.as_mut().poll_next(context)
    }
}

/// What a model costs, in US dollars per token.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Price {
    pub prompt: f64,
    pub completion: f64,
}

/// A model a provider offers.
#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub id: String,
    pub name: String,
    /// How many tokens of prompt and reply together the model takes.
    pub context_length: u32,
    pub price: Price,
}

/// A chat provider. The prompt builder speaks this interface and knows nothing
/// of the provider behind it.
pub trait Backend {
    /// Asks for a reply and streams it. The result is `Err` when the provider
    /// turned the request down; a failure that arrives once the reply is under
    /// way comes out of the stream instead.
    fn reply(
        &self,
        request: &Request,
    ) -> impl Future<Output = Result<Events, ProviderError>> + Send;

    /// The models on offer, each with its context size and its price.
    fn models(&self) -> impl Future<Output = Result<Vec<Model>, ProviderError>> + Send;
}
