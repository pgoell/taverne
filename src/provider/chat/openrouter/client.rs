use std::collections::VecDeque;

use futures_util::StreamExt;
use serde_json::Value;

use std::collections::BTreeMap;

use crate::provider::backend::{
    Backend, Effort, Event, Events, Model, Request, Routing, Sampling, Verbosity,
};
use crate::provider::chat::openrouter::cache::{self, Sent};
use crate::provider::chat::openrouter::models;
use crate::provider::chat::{claude, compatible, gemini};
use crate::provider::error::ProviderError;
use crate::provider::http::{self, stream};
use crate::provider::key::Key;

/// OpenRouter's API root.
pub const BASE: &str = "https://openrouter.ai/api/v1";

/// The environment variable that holds the API key.
pub const KEY_VAR: &str = "OPENROUTER_API_KEY";

/// OpenRouter lists the referer and the title on the account's activity page,
/// and SillyTavern sends the same pair.
/// <https://openrouter.ai/docs/api-reference/overview>
pub(crate) const REFERER: &str = "https://github.com/pgoell/taverne";

/// A client for OpenRouter's chat completions API.
#[derive(Clone)]
pub struct Client {
    http: http::Client,
    base: String,
    key: Key,
}

impl Client {
    /// `base` is the API root, [`BASE`] or the address of a test's own server.
    pub fn new(key: Key, base: impl Into<String>) -> Self {
        Self {
            http: http::Client::from_env(),
            base: base.into(),
            key,
        }
    }

    /// The same client, enforcing `policy` on outbound requests.
    #[must_use]
    pub fn with_policy(mut self, policy: http::Policy) -> Self {
        self.http = http::Client::with_policy(policy);
        self
    }

    /// Whether reasoning is active for `request` on OpenRouter, either because
    /// the wire sends an explicit effort or because the routed model reasons
    /// by default under its upstream wire or family rules.
    pub fn reasoning_active(&self, request: &Request) -> bool {
        let explicit = thinking(request)
            .and_then(|thinking| thinking.effort)
            .is_some_and(|effort| effort != Effort::None);
        if explicit {
            return true;
        }
        let slug = request.model.rsplit('/').next().unwrap_or(&request.model);
        gemini::client::Client::thinks_for(slug, request)
            || claude::client::Client::thinks_for(&slug.replace('.', "-"), request)
            || compatible::always_reasons(slug)
    }

    fn signed(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        request
            .header("Authorization", self.key.bearer())
            .header("HTTP-Referer", REFERER)
            .header("X-Title", crate::NAME)
    }
}

impl Backend for Client {
    async fn reply(&self, request: &Request) -> Result<Events, ProviderError> {
        let response = self
            .signed(self.http.post(format!("{}/chat/completions", self.base))?)
            .json(&Wire::new(request))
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
            stream::Choices::new(deltas),
            request.model.clone(),
            self.key.clone(),
        )))
    }

    async fn models(&self) -> Result<Vec<Model>, ProviderError> {
        let response = self
            .signed(self.http.get(format!("{}/models", self.base))?)
            .send()
            .await?;
        let status = response.status();
        let body = response.text().await?;
        if !status.is_success() {
            return Err(ProviderError::from_api(
                Some(status.as_u16()),
                &body,
                "",
                &self.key,
            ));
        }
        models::parse(&body)
    }
}

/// A chat completion carries the reply in `delta`, where the reasoning has a
/// field of its own.
/// <https://openrouter.ai/docs/api-reference/streaming>
fn deltas(choice: &Value, ready: &mut VecDeque<Event>) {
    if let Some(text) = stream::text(&choice["delta"]["reasoning"]) {
        ready.push_back(Event::Reasoning(text));
    }
    if let Some(text) = stream::text(&choice["delta"]["content"]) {
        ready.push_back(Event::Text(text));
    }
}

/// The request body, which carries the sampler settings as its own fields.
/// <https://openrouter.ai/docs/api-reference/chat-completion>
#[derive(serde::Serialize)]
struct Wire<'a> {
    model: &'a str,
    messages: Vec<Sent<'a>>,
    stream: bool,
    usage: Accounting,
    #[serde(flatten)]
    sampling: &'a Sampling,
    #[serde(skip_serializing_if = "Option::is_none")]
    reasoning: Option<Thinking>,
    #[serde(skip_serializing_if = "Option::is_none")]
    include_reasoning: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    provider: Option<&'a Routing>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    logit_bias: &'a BTreeMap<u32, f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    verbosity: Option<Verbosity>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    plugins: Vec<Plugin>,
    #[serde(skip_serializing_if = "Option::is_none")]
    transforms: Option<Vec<&'static str>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tools: Vec<Offered<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tool_choice: Option<&'static str>,
}

/// A tool as `registerFunctionToolsOpenAI` in SillyTavern's
/// `public/scripts/tool-calling.js` offers it, with `tool_choice: auto`.
/// <https://openrouter.ai/docs/features/tool-calling>
#[derive(serde::Serialize)]
struct Offered<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    function: Defined<'a>,
}

#[derive(serde::Serialize)]
struct Defined<'a> {
    name: &'a str,
    description: &'a str,
    parameters: &'a Value,
}

/// Asks for the token counts, the cached part of the prompt among them, in the
/// last chunk of the reply.
/// <https://openrouter.ai/docs/use-cases/usage-accounting>
#[derive(serde::Serialize)]
struct Accounting {
    include: bool,
}

/// `exclude` keeps the reasoning out of the reply while the model still
/// thinks, which is how SillyTavern's `/generate` asks OpenRouter for it.
#[derive(serde::Serialize)]
struct Thinking {
    exclude: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    effort: Option<Effort>,
}

/// <https://openrouter.ai/docs/guides/features/plugins/web-search>
#[derive(serde::Serialize)]
struct Plugin {
    id: &'static str,
}

/// <https://openrouter.ai/docs/guides/features/message-transforms>
const MIDDLE_OUT: &str = "middle-out";

/// The `reasoning` object OpenRouter's wire body sends for `request`, if any.
fn thinking(request: &Request) -> Option<Thinking> {
    request
        .reasoning
        .filter(|_| !request.in_tool_round())
        .map(|reasoning| Thinking {
            exclude: !reasoning.include,
            effort: reasoning.effort,
        })
}

impl<'a> Wire<'a> {
    fn new(request: &'a Request) -> Self {
        let reasoning = thinking(request);
        Self {
            model: &request.model,
            messages: cache::sent(&request.model, &request.messages, &request.caching),
            stream: true,
            usage: Accounting { include: true },
            sampling: &request.sampling,
            include_reasoning: reasoning.as_ref().map(|thinking| !thinking.exclude),
            reasoning,
            provider: (!request.routing.is_default()).then_some(&request.routing),
            logit_bias: &request.logit_bias,
            verbosity: request.verbosity,
            plugins: if request.web_search {
                vec![Plugin { id: "web" }]
            } else {
                Vec::new()
            },
            transforms: request
                .middle_out
                .map(|on| if on { vec![MIDDLE_OUT] } else { Vec::new() }),
            tools: request
                .tools
                .iter()
                .map(|tool| Offered {
                    kind: "function",
                    function: Defined {
                        name: &tool.name,
                        description: &tool.description,
                        parameters: &tool.parameters,
                    },
                })
                .collect(),
            tool_choice: (!request.tools.is_empty()).then_some(if request.may_call {
                "auto"
            } else {
                "none"
            }),
        }
    }
}
