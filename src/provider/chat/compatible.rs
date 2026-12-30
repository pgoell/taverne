//! The chat completion APIs that speak OpenAI's shape. Each takes its own
//! subset of the sampler settings and turns down a request that names one it
//! does not know, so the body sends what SillyTavern 1.19.0 sends each of
//! them: `sendMistralAIRequest`, `sendDeepSeekRequest`, `sendXaiRequest` and
//! the shared path of `src/endpoints/backends/chat-completions.js`, after the
//! per-source changes of `createGenerationParameters` in
//! `public/scripts/openai.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/backends/chat-completions.js>).

use std::collections::VecDeque;

use futures_util::StreamExt;
use serde_json::{Map, Value, json};

use crate::provider::backend::{
    Backend, Effort, Event, Events, Inputs, Model, Price, Request, Role,
};
use crate::provider::chat::gemini;
use crate::provider::chat::openrouter::cache;
use crate::provider::error::ProviderError;
use crate::provider::http::{self, stream};
use crate::provider::key::Key;

/// An API that speaks OpenAI's chat completion shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dialect {
    OpenAi,
    Mistral,
    Groq,
    DeepSeek,
    XAi,
    Perplexity,
    /// Cohere's compatibility API.
    /// <https://docs.cohere.com/docs/compatibility-api>
    Cohere,
    /// Subquadratic's SubQ API.
    /// <https://docs.subq.ai/endpoints/chat-completions-api/>
    SubQ,
    /// A server of the user's choosing, at the URL they give.
    Custom,
}

impl Dialect {
    /// The API root SillyTavern sends to. A custom server has none.
    pub fn base(self) -> &'static str {
        match self {
            Self::OpenAi => "https://api.openai.com/v1",
            Self::Mistral => "https://api.mistral.ai/v1",
            Self::Groq => "https://api.groq.com/openai/v1",
            Self::DeepSeek => "https://api.deepseek.com/beta",
            Self::XAi => "https://api.x.ai/v1",
            Self::Perplexity => "https://api.perplexity.ai",
            Self::Cohere => "https://api.cohere.ai/compatibility/v1",
            Self::SubQ => "https://api.subq.ai/v1",
            Self::Custom => "",
        }
    }

    /// Whether the API takes `stream_options`, which asks for the usage in
    /// the last chunk. Mistral and Perplexity send it unasked and turn the
    /// field down.
    fn asks_usage(self) -> bool {
        matches!(
            self,
            Self::OpenAi | Self::Groq | Self::DeepSeek | Self::XAi | Self::SubQ | Self::Custom
        )
    }

    /// Whether `delta.reasoning` is text to show. SubQ's is an encrypted
    /// blob, which its documentation tells a client not to read as the reply.
    /// <https://docs.subq.ai/endpoints/chat-completions-api/>
    fn shows_reasoning(self) -> bool {
        self != Self::SubQ
    }

    /// Whether a reply the prompt ends on is continued, through the `prefix`
    /// flag of Mistral's and DeepSeek's beta API.
    /// <https://docs.mistral.ai/api/#tag/chat>
    /// <https://api-docs.deepseek.com/guides/chat_prefix_completion>
    fn prefixes(self) -> bool {
        matches!(self, Self::Mistral | Self::DeepSeek)
    }
}

/// A client for one OpenAI-style API.
#[derive(Clone)]
pub struct Client {
    http: http::Client,
    dialect: Dialect,
    base: String,
    key: Key,
}

impl Client {
    /// `base` is the API root: [`Dialect::base`], a custom server's URL, or a
    /// test's own server. An empty key sends no `Authorization`, as a local
    /// server wants.
    pub fn new(dialect: Dialect, key: Key, base: impl Into<String>) -> Self {
        Self {
            http: http::Client::from_env(),
            dialect,
            base: base.into().trim_end_matches('/').to_owned(),
            key,
        }
    }

    /// The same client, enforcing `policy` on outbound requests.
    #[must_use]
    pub fn with_policy(mut self, policy: http::Policy) -> Self {
        self.http = http::Client::with_policy(policy);
        self
    }

    /// Whether reasoning is active for `request` on this dialect, either
    /// because the wire enables it or because the dialect/model always reasons.
    pub fn reasoning_active(&self, request: &Request) -> bool {
        let model = request.model.as_str();
        let effort = request.reasoning.and_then(|r| r.effort);
        match self.dialect {
            Dialect::SubQ => true,
            Dialect::DeepSeek => deepseek_thinking(request)
                .map_or_else(|| always_reasons(model), |kind| kind == "enabled"),
            Dialect::OpenAi | Dialect::Custom => {
                always_reasons(model)
                    || gemini::client::Client::thinks_for(slug(model), request)
                    || openai_effort(model, effort).is_some_and(|e| e != Effort::None)
            }
            Dialect::XAi => always_reasons(model) || xai_effort(model, effort).is_some(),
            Dialect::Groq | Dialect::Perplexity => {
                always_reasons(model) || effort.is_some_and(|e| e != Effort::None)
            }
            Dialect::Mistral | Dialect::Cohere => always_reasons(model),
        }
    }

    fn signed(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        if self.key.is_empty() {
            request
        } else {
            request.header("Authorization", self.key.bearer())
        }
    }

    /// Cohere lists its models on its own API, not the compatibility one.
    /// <https://docs.cohere.com/reference/list-models>
    fn models_url(&self) -> String {
        match self.dialect {
            Dialect::Cohere => format!(
                "{}/v1/models?endpoint=chat",
                self.base.trim_end_matches("/compatibility/v1")
            ),
            _ => format!("{}/models", self.base),
        }
    }
}

impl Backend for Client {
    async fn reply(&self, request: &Request) -> Result<Events, ProviderError> {
        let response = self
            .signed(self.http.post(format!("{}/chat/completions", self.base))?)
            .json(&body(self.dialect, request))
            .send()
            .await?;
        let status = response.status();
        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            return Err(ProviderError::from_api(
                Some(status.as_u16()),
                &body,
                &request.model,
                &self.key,
            ));
        }
        let body = response
            .bytes_stream()
            .map(|chunk| chunk.map(|bytes| bytes.to_vec()));
        Ok(Events::new(stream::events(
            body,
            stream::Choices::new(if self.dialect.shows_reasoning() {
                deltas
            } else {
                answer
            }),
            request.model.clone(),
            self.key.clone(),
        )))
    }

    async fn models(&self) -> Result<Vec<Model>, ProviderError> {
        if self.dialect == Dialect::Perplexity {
            return Ok(PERPLEXITY.iter().map(|id| listed(id, 0, false)).collect());
        }
        let response = self
            .signed(self.http.get(self.models_url())?)
            .send()
            .await?;
        let status = response.status();
        let text = response.text().await?;
        if !status.is_success() {
            return Err(ProviderError::from_api(
                Some(status.as_u16()),
                &text,
                "",
                &self.key,
            ));
        }
        Ok(parse_models(self.dialect, &text))
    }
}

/// Perplexity offers no model list, so SillyTavern names its models itself.
/// <https://docs.perplexity.ai/getting-started/models>
const PERPLEXITY: [&str; 5] = [
    "sonar",
    "sonar-pro",
    "sonar-reasoning",
    "sonar-reasoning-pro",
    "sonar-deep-research",
];

fn listed(id: &str, context_length: u32, image: bool) -> Model {
    Model {
        id: id.to_owned(),
        name: id.to_owned(),
        context_length,
        price: Price::default(),
        inputs: Inputs {
            image,
            ..Inputs::default()
        },
        reasoning: false,
    }
}

/// The `data` list of `/models`, or Cohere's `models`. Mistral and Groq name
/// the context size, and Mistral whether a model sees pictures; OpenAI says
/// neither, so its pictures go by the model families that take them.
fn parse_models(dialect: Dialect, text: &str) -> Vec<Model> {
    let parsed: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    let list = parsed["data"]
        .as_array()
        .or_else(|| parsed["models"].as_array())
        .cloned()
        .unwrap_or_default();
    list.iter()
        .filter_map(|entry| {
            let id = entry["id"].as_str().or_else(|| entry["name"].as_str())?;
            let context = ["context_length", "context_window", "max_context_length"]
                .iter()
                .find_map(|field| entry[*field].as_u64())
                .and_then(|tokens| u32::try_from(tokens).ok())
                .unwrap_or_default();
            let image = entry["capabilities"]["vision"].as_bool().unwrap_or(false)
                || (dialect == Dialect::OpenAi && sees(id));
            Some(listed(id, context, image))
        })
        .collect()
}

fn sees(model: &str) -> bool {
    ["gpt-4o", "gpt-4.1", "gpt-5", "o1", "o3", "o4", "chatgpt-4o"]
        .iter()
        .any(|family| model.starts_with(family))
}

/// The reply in `delta.content`, and the reasoning in `delta.reasoning` or in
/// `delta.reasoning_content`, which DeepSeek, xAI and most local servers use.
/// <https://api-docs.deepseek.com/guides/reasoning_model>
fn deltas(choice: &Value, ready: &mut VecDeque<Event>) {
    let delta = &choice["delta"];
    if let Some(text) =
        stream::text(&delta["reasoning_content"]).or_else(|| stream::text(&delta["reasoning"]))
    {
        ready.push_back(Event::Reasoning(text));
    }
    if let Some(text) = stream::text(&delta["content"]) {
        ready.push_back(Event::Text(text));
    }
}

/// The reply in `delta.content` alone, for an API whose reasoning is not text.
fn answer(choice: &Value, ready: &mut VecDeque<Event>) {
    if let Some(text) = stream::text(&choice["delta"]["content"]) {
        ready.push_back(Event::Text(text));
    }
}

/// OpenAI's reasoning models, which take `max_completion_tokens` and no
/// sampler settings.
fn openai_reasoner(model: &str) -> bool {
    ["o1", "o3", "o4"]
        .iter()
        .any(|family| model.starts_with(family))
}

/// xAI's reasoning families (`grok-3-mini`, `grok-4`, `grok-code`), excluding
/// explicit `non-reasoning` variants.
fn grok_reasoner(model: &str) -> bool {
    !model.contains("non-reasoning")
        && (model.contains("grok-3-mini")
            || model.contains("grok-4")
            || model.contains("grok-code"))
}

/// The model name after any `<provider>/` routing prefix.
pub(crate) fn slug(model: &str) -> &str {
    model.rsplit('/').next().unwrap_or(model)
}

/// Models that reason by default even when no `reasoning_effort` is sent,
/// whether called directly or routed under a `<provider>/<model>` slug.
pub(crate) fn always_reasons(model: &str) -> bool {
    let slug = slug(model);
    if slug.contains("non-reasoning") {
        return false;
    }
    openai_reasoner(slug)
        || grok_reasoner(slug)
        || slug.contains("gpt-oss")
        || slug.starts_with("qwen3")
        || slug.contains("reasoning")
        || slug.contains("reasoner")
        || slug.contains("thinking")
        || slug.contains("deep-research")
        || slug.starts_with("deepseek-r1")
        || slug.starts_with("qwq")
        || slug.starts_with("magistral")
}

/// The `thinking.type` value DeepSeek's wire body sends for `request`, if any.
fn deepseek_thinking(request: &Request) -> Option<&'static str> {
    request.reasoning.map(|reasoning| {
        if reasoning.include && !request.in_tool_round() {
            "enabled"
        } else {
            "disabled"
        }
    })
}

/// The `reasoning_effort` value OpenAI's wire body sends for `model`.
fn openai_effort(model: &str, effort: Option<Effort>) -> Option<Effort> {
    (openai_reasoner(model) || model.contains("gpt-5")).then_some(effort)?
}

/// The `reasoning_effort` value xAI's wire body sends for `model`.
fn xai_effort(model: &str, effort: Option<Effort>) -> Option<&'static str> {
    (grok_reasoner(model) && model.contains("grok-3-mini"))
        .then_some(effort)?
        .map(|e| if e == Effort::High { "high" } else { "low" })
}

/// The request body for `dialect`.
pub(crate) fn body(dialect: Dialect, request: &Request) -> Value {
    let model = request.model.as_str();
    let mut body = Map::new();
    body.insert("model".into(), json!(model));
    let mut messages =
        serde_json::to_value(cache::sent(model, &request.messages, &request.caching))
            .unwrap_or_else(|_| json!([]));
    if dialect.prefixes()
        && request
            .messages
            .last()
            .is_some_and(|last| last.role == Role::Assistant)
        && let Some(last) = messages.as_array_mut().and_then(|all| all.last_mut())
    {
        last["prefix"] = json!(true);
    }
    body.insert("messages".into(), messages);
    body.insert("stream".into(), json!(true));
    if dialect.asks_usage() {
        body.insert("stream_options".into(), json!({ "include_usage": true }));
    }
    let sampling = &request.sampling;
    let mut put = |key: &str, value: Option<Value>| {
        if let Some(value) = value {
            body.insert(key.to_owned(), value);
        }
    };
    put("temperature", sampling.temperature.map(Value::from));
    put("top_p", sampling.top_p.map(Value::from));
    put(
        "frequency_penalty",
        sampling.frequency_penalty.map(Value::from),
    );
    put(
        "presence_penalty",
        sampling.presence_penalty.map(Value::from),
    );
    put("max_tokens", sampling.max_tokens.map(Value::from));
    put("seed", sampling.seed.map(Value::from));
    put(
        "stop",
        (!sampling.stop.is_empty()).then(|| json!(sampling.stop)),
    );
    if matches!(dialect, Dialect::OpenAi | Dialect::Custom) && !request.logit_bias.is_empty() {
        put("logit_bias", Some(json!(request.logit_bias)));
    }
    if !request.tools.is_empty() && dialect != Dialect::Perplexity {
        let tools: Vec<Value> = request
            .tools
            .iter()
            .map(|tool| {
                json!({
                    "type": "function",
                    "function": {
                        "name": tool.name,
                        "description": tool.description,
                        "parameters": tool.parameters,
                    },
                })
            })
            .collect();
        put("tools", Some(Value::Array(tools)));
        put(
            "tool_choice",
            Some(json!(if request.may_call { "auto" } else { "none" })),
        );
    }
    let effort = request.reasoning.and_then(|reasoning| reasoning.effort);
    let effort_json = effort.map(|effort| json!(effort));
    match dialect {
        Dialect::OpenAi | Dialect::Custom => openai(&mut body, model, request, effort),
        Dialect::Mistral => {
            if let Some(seed) = body.remove("seed") {
                body.insert("random_seed".into(), seed);
            }
            body.insert("safe_prompt".into(), json!(false));
        }
        Dialect::Groq => {
            put_some(&mut body, "reasoning_effort", effort_json);
        }
        Dialect::DeepSeek => {
            if body.get("top_p").and_then(Value::as_f64) == Some(0.0) {
                body.insert("top_p".into(), json!(f64::EPSILON));
            }
            if let Some(kind) = deepseek_thinking(request) {
                body.insert("thinking".into(), json!({ "type": kind }));
            }
        }
        Dialect::XAi => xai(&mut body, model, effort),
        Dialect::Perplexity => {
            body.remove("stop");
            body.remove("seed");
            put_some(&mut body, "top_k", request.sampling.top_k.map(Value::from));
            put_some(&mut body, "reasoning_effort", effort_json);
        }
        Dialect::Cohere => cohere(&mut body),
        Dialect::SubQ => subq(&mut body, effort_json),
    }
    Value::Object(body)
}

fn put_some(body: &mut Map<String, Value>, key: &str, value: Option<Value>) {
    if let Some(value) = value {
        body.insert(key.to_owned(), value);
    }
}

/// OpenAI's reasoning models and GPT-5 take `max_completion_tokens`, and
/// most of them no sampler settings; `reasoning_effort` and `verbosity` go to
/// the models that take them.
/// <https://platform.openai.com/docs/guides/reasoning>
fn openai(body: &mut Map<String, Value>, model: &str, request: &Request, effort: Option<Effort>) {
    let gpt5 = model.contains("gpt-5");
    let reasoner = openai_reasoner(model) || gpt5;
    if reasoner {
        if let Some(tokens) = body.remove("max_tokens") {
            body.insert("max_completion_tokens".into(), tokens);
        }
        let keeps_sampling = gpt5 && !model.contains("chat-latest") && effort.is_none();
        let dropped: &[&str] = if keeps_sampling && model.contains("gpt-5.") {
            &[
                "frequency_penalty",
                "presence_penalty",
                "logit_bias",
                "stop",
            ]
        } else {
            &[
                "temperature",
                "top_p",
                "frequency_penalty",
                "presence_penalty",
                "logit_bias",
                "stop",
            ]
        };
        for key in dropped {
            body.remove(*key);
        }
        put_some(
            body,
            "reasoning_effort",
            openai_effort(model, effort).map(|e| json!(e)),
        );
    }
    if gpt5 && let Some(verbosity) = request.verbosity {
        body.insert("verbosity".into(), json!(verbosity));
    }
}

/// xAI's Grok 4 and Grok 3 Mini take no penalties and no stop strings, and
/// only Grok 3 Mini takes an effort, `low` or `high`.
/// <https://docs.x.ai/docs/guides/reasoning>
fn xai(body: &mut Map<String, Value>, model: &str, effort: Option<Effort>) {
    let reasoning = grok_reasoner(model);
    if reasoning || model.contains("grok-4") {
        body.remove("presence_penalty");
        body.remove("frequency_penalty");
        if reasoning {
            body.remove("stop");
        }
    }
    put_some(
        body,
        "reasoning_effort",
        xai_effort(model, effort).map(Value::from),
    );
}

/// SubQ turns down a `temperature` other than 1, more than four stop strings
/// and a `reasoning_effort` of `none`, since its models always reason.
/// <https://docs.subq.ai/endpoints/chat-completions-api/>
fn subq(body: &mut Map<String, Value>, effort: Option<Value>) {
    body.remove("temperature");
    if let Some(Value::Array(stops)) = body.get_mut("stop") {
        stops.truncate(4);
    }
    put_some(
        body,
        "reasoning_effort",
        effort.filter(|effort| effort != &json!("none")),
    );
}

/// Cohere takes `top_p` between 0.01 and 0.99, penalties between 0 and 1, and
/// at most five stop strings.
/// <https://docs.cohere.com/reference/chat>
fn cohere(body: &mut Map<String, Value>) {
    let clamp = |body: &mut Map<String, Value>, key: &str, low: f64, high: f64| {
        if let Some(value) = body.get(key).and_then(Value::as_f64) {
            body.insert(key.to_owned(), json!(value.clamp(low, high)));
        }
    };
    clamp(body, "top_p", 0.01, 0.99);
    clamp(body, "frequency_penalty", 0.0, 1.0);
    clamp(body, "presence_penalty", 0.0, 1.0);
    if let Some(Value::Array(stops)) = body.get_mut("stop") {
        stops.truncate(5);
    }
}
