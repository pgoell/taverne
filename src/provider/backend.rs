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
    /// The result of a tool the model called.
    Tool,
}

/// A tool the model may call.
#[derive(Clone, Debug, PartialEq)]
pub struct Tool {
    pub name: String,
    pub description: String,
    /// The JSON Schema of the arguments the tool takes.
    pub parameters: serde_json::Value,
}

/// A call of a tool the model asked for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToolCall {
    /// What the result names to answer this call.
    pub id: String,
    pub name: String,
    /// The arguments as the model wrote them, which should be JSON but may
    /// not be.
    pub arguments: String,
}

/// One message of the prompt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub role: Role,
    pub content: String,
    /// Who speaks it, which the chat completion API takes apart from the
    /// role.
    pub name: Option<String>,
    /// The pictures, videos and sounds that go with the text, in order.
    pub media: Vec<Medium>,
    /// The tools an assistant message calls.
    pub tool_calls: Vec<ToolCall>,
    /// The call a tool message answers.
    pub tool_call_id: Option<String>,
}

impl Message {
    /// A message of text alone, with no name.
    pub fn text(role: Role, content: impl Into<String>) -> Self {
        Self {
            role,
            content: content.into(),
            name: None,
            media: Vec::new(),
            tool_calls: Vec::new(),
            tool_call_id: None,
        }
    }
}

/// A picture, video or sound sent with a message, as a `data:` URL.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Medium {
    Image {
        url: String,
        detail: Detail,
    },
    Video {
        url: String,
    },
    /// A sound: its bytes in base64, and its format, such as `mp3` or `wav`.
    Audio {
        data: String,
        format: String,
    },
}

/// How closely the model looks at a picture: `inline_image_quality` of a
/// SillyTavern preset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Detail {
    #[default]
    Auto,
    Low,
    High,
}

/// What a model takes besides text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Inputs {
    pub image: bool,
    pub video: bool,
    pub audio: bool,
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

/// How long a provider keeps a cached prefix after its last read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub enum Lifetime {
    #[default]
    #[serde(rename = "5m")]
    FiveMinutes,
    #[serde(rename = "1h")]
    OneHour,
}

/// Where to mark the prompt for a provider that caches only what it is told
/// to: the `claude` block of SillyTavern's `default/config.yaml`. The default
/// marks nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Caching {
    /// `cachingAtDepth`: how many changes of role from the end of the history
    /// the breakpoint sits, not counting a reply the prompt ends on.
    pub at_depth: Option<usize>,
    /// `enableSystemPromptCache`: a breakpoint at the end of the system
    /// prompts the request opens with.
    pub system_prompt: bool,
    /// `extendedTTL`.
    pub lifetime: Lifetime,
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
    pub caching: Caching,
    /// The tools the model is told of. None, and the model is told of none.
    pub tools: Vec<Tool>,
    /// Whether the model may call them. A request whose messages hold tool
    /// calls still names the tools when it may not, so that the provider
    /// takes those calls and the cached prefix, which begins with the tools,
    /// stays the same.
    pub may_call: bool,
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
            caching: Caching::default(),
            tools: Vec::new(),
            may_call: true,
        }
    }

    /// The reasoning a provider's wire asks for. There is none while the prompt
    /// ends on tool results after an assistant tool-call turn, because taverne
    /// does not preserve prior thinking blocks or `reasoning_content`: Claude asks the
    /// assistant tool-use turn to open with its thinking block
    /// (<https://docs.claude.com/en/docs/build-with-claude/extended-thinking#extended-thinking-with-tool-use>),
    /// DeepSeek rejects thinking mode unless `reasoning_content` is echoed, and
    /// OpenRouter forwards to both.
    pub fn effective_reasoning(&self) -> Option<Reasoning> {
        self.reasoning.filter(|_| !self.in_tool_round())
    }

    fn in_tool_round(&self) -> bool {
        self.messages
            .iter()
            .rev()
            .find(|message| message.role != Role::Tool)
            .is_some_and(|message| {
                message.role == Role::Assistant && !message.tool_calls.is_empty()
            })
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
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Text for the person to read.
    Text(String),
    /// The model's reasoning, which belongs apart from the text.
    Reasoning(String),
    Finish(Finish),
    /// The tokens the reply was billed for, which arrives once, at its end.
    Usage(Usage),
    /// The tools the model calls, whole, once the reply has ended.
    ToolCalls(Vec<ToolCall>),
}

/// Filters a USD cost to finite, non-negative numbers.
pub fn valid_cost(cost: f64) -> Option<f64> {
    (cost.is_finite() && cost >= 0.0).then_some(cost)
}

/// The tokens and USD cost one reply was billed for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Usage {
    /// Every token of the prompt, cached or not.
    pub prompt: u64,
    /// The tokens of the prompt read from the provider's cache.
    pub cached: u64,
    pub completion: u64,
    /// Total USD billed for the reply, when reported or computed.
    pub cost: Option<f64>,
}

impl Usage {
    /// The tokens of the prompt the provider read afresh.
    pub fn uncached(&self) -> u64 {
        self.prompt.saturating_sub(self.cached)
    }

    /// Combines two optional USD costs, keeping whichever side is known.
    pub fn sum_cost(one: Option<f64>, other: Option<f64>) -> Option<f64> {
        match (one, other) {
            (Some(a), Some(b)) => valid_cost(a + b),
            (a, b) => a.or(b),
        }
    }

    /// Reads stored usage from a chat message's `extra` object.
    pub fn from_extra(extra: &serde_json::Value) -> Option<Self> {
        let usage = extra.get("usage")?.as_object()?;
        Some(Self {
            prompt: usage
                .get("prompt")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or_default(),
            cached: usage
                .get("cached")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or_default(),
            completion: usage
                .get("completion")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or_default(),
            cost: usage
                .get("cost")
                .and_then(serde_json::Value::as_f64)
                .and_then(valid_cost),
        })
    }
}

impl std::ops::Add for Usage {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            prompt: self.prompt + other.prompt,
            cached: self.cached + other.cached,
            completion: self.completion + other.completion,
            cost: Self::sum_cost(self.cost, other.cost),
        }
    }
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
    /// Discounted rate per prompt token read from the provider's cache, when advertised.
    pub cache_read: Option<f64>,
}

impl Price {
    /// Estimates the USD cost of `usage` from per-token prices, or `None` when
    /// the model has no known non-zero pricing.
    pub fn cost(self, usage: Usage) -> Option<f64> {
        if self.prompt <= 0.0 && self.completion <= 0.0 {
            return None;
        }
        let cached_rate = self.cache_read.unwrap_or(self.prompt);
        let total = usage.uncached() as f64 * self.prompt
            + usage.cached as f64 * cached_rate
            + usage.completion as f64 * self.completion;
        valid_cost(total)
    }
}

/// A model a provider offers.
#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub id: String,
    pub name: String,
    /// How many tokens of prompt and reply together the model takes.
    pub context_length: u32,
    pub price: Price,
    pub inputs: Inputs,
    /// Whether the provider advertises reasoning support for this model.
    pub reasoning: bool,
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
