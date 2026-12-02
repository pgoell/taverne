use std::collections::VecDeque;

use futures_util::StreamExt;
use serde_json::{Map, Value};

use crate::provider::backend::{Event, Events};
use crate::provider::chat::openrouter::client::REFERER;
use crate::provider::error::ProviderError;
use crate::provider::key::Key;
use crate::provider::stream;
use crate::provider::text::samplers::{self, Samplers, Setting};
use crate::provider::text::stops;

/// A server that takes a prompt and streams a completion. Every one of them
/// speaks the OpenAI `/v1/completions` shape and differs in which samplers it
/// accepts, and under which names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Endpoint {
    /// <https://openrouter.ai/docs/api-reference/completion>
    OpenRouter,
    /// <https://github.com/ggml-org/llama.cpp/blob/master/tools/server/README.md>
    LlamaCpp,
    /// <https://docs.vllm.ai/en/stable/serving/openai_compatible_server.html>
    Vllm,
    /// <https://github.com/theroyallab/tabbyAPI/wiki/API-Reference>
    Tabby,
    /// text-generation-webui.
    /// <https://github.com/oobabooga/text-generation-webui/wiki/12-%E2%80%90-OpenAI-API>
    Ooba,
    /// KoboldCpp serving its OpenAI-compatible endpoint.
    /// <https://lite.koboldai.net/koboldcpp_api>
    KoboldCpp,
    /// Any other server that speaks the OpenAI shape and nothing beyond it.
    Generic,
}

impl Endpoint {
    /// Every server this module knows.
    pub const ALL: &'static [Self] = &[
        Self::OpenRouter,
        Self::LlamaCpp,
        Self::Vllm,
        Self::Tabby,
        Self::Ooba,
        Self::KoboldCpp,
        Self::Generic,
    ];

    /// What SillyTavern's `textgenerationwebui_settings.type` calls it, a
    /// `textgen_types` value of `public/scripts/textgen-settings.js`
    /// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/textgen-settings.js>).
    pub fn slug(self) -> &'static str {
        match self {
            Self::OpenRouter => "openrouter",
            Self::LlamaCpp => "llamacpp",
            Self::Vllm => "vllm",
            Self::Tabby => "tabby",
            Self::Ooba => "ooba",
            Self::KoboldCpp => "koboldcpp",
            Self::Generic => "generic",
        }
    }

    /// The server a `type` names, `None` for one of SillyTavern's types that
    /// taverne cannot ask yet.
    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|found| found.slug() == slug)
    }
}

/// A completion to ask for. The prompt is one string: whoever built it has
/// already laid the chat out in the model's instruct format.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Completion {
    pub model: String,
    pub prompt: String,
    pub samplers: Samplers,
}

impl Completion {
    pub fn new(model: impl Into<String>, prompt: impl Into<String>) -> Self {
        Self {
            model: model.into(),
            prompt: prompt.into(),
            samplers: Samplers::default(),
        }
    }
}

/// A completion on its way. `events` carries the same events as a chat reply,
/// and dropping it stops the request.
pub struct Reply {
    pub events: Events,
    /// The settings the preset held that this server does not take. Nothing
    /// else tells the person at the keyboard that a sampler had no effect.
    pub dropped: Vec<Setting>,
}

impl std::fmt::Debug for Reply {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.debug_struct("Reply")
            .field("dropped", &self.dropped)
            .finish_non_exhaustive()
    }
}

/// A client for one completions endpoint.
pub struct Client {
    http: reqwest::Client,
    endpoint: Endpoint,
    base: String,
    key: Option<Key>,
}

impl Client {
    /// `base` is the API root, with the version in it and no trailing slash:
    /// `https://openrouter.ai/api/v1` or `http://127.0.0.1:8080/v1`. A server
    /// on the same machine usually wants no key.
    ///
    /// Hands the process rustls' `ring` provider when it has none yet: reqwest
    /// is built without a default provider, which keeps `aws-lc` and its
    /// licence out of the dependency tree.
    pub fn new(endpoint: Endpoint, base: impl Into<String>, key: Option<Key>) -> Self {
        let _ = rustls::crypto::ring::default_provider().install_default();
        Self {
            http: reqwest::Client::new(),
            endpoint,
            base: base.into(),
            key,
        }
    }

    /// Asks for a completion and streams it. The result is `Err` when the
    /// server turned the request down; a failure that arrives once the
    /// completion is under way comes out of the stream instead.
    pub async fn reply(&self, completion: &Completion) -> Result<Reply, ProviderError> {
        let (body, dropped) = self.body(completion);
        let response = self
            .signed(self.http.post(format!("{}/completions", self.base)))
            .json(&body)
            .send()
            .await?;
        let status = response.status();
        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            return Err(ProviderError::from_api(
                Some(status.as_u16()),
                &body,
                &completion.model,
                &self.secret(),
            ));
        }
        let body = response
            .bytes_stream()
            .map(|chunk| chunk.map(|bytes| bytes.to_vec()));
        let events = stream::events(
            body,
            stream::Choices::new(deltas),
            completion.model.clone(),
            self.secret(),
        );
        Ok(Reply {
            events: Events::new(stops::cut(events, completion.samplers.common.stop.clone())),
            dropped,
        })
    }

    /// The settings the server takes, in a body of its own shape.
    /// <https://platform.openai.com/docs/api-reference/completions/create>
    fn body(&self, completion: &Completion) -> (Value, Vec<Setting>) {
        let (fields, dropped) = samplers::map(&completion.samplers, self.endpoint);
        let mut body = Map::new();
        body.insert("model".to_owned(), completion.model.clone().into());
        body.insert("prompt".to_owned(), completion.prompt.clone().into());
        body.insert("stream".to_owned(), true.into());
        body.extend(fields);
        (Value::Object(body), dropped)
    }

    fn signed(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        let request = match &self.key {
            Some(key) => request.header("Authorization", key.bearer()),
            None => request,
        };
        if self.endpoint == Endpoint::OpenRouter {
            return request
                .header("HTTP-Referer", REFERER)
                .header("X-Title", crate::NAME);
        }
        request
    }

    /// What to take out of text that came back from the server. A server that
    /// asks for no key has no secret to hide.
    fn secret(&self) -> Key {
        self.key.clone().unwrap_or_else(|| Key::new(""))
    }
}

/// A text completion carries the reply in `text`, and no reasoning.
/// <https://openrouter.ai/docs/api-reference/completion>
fn deltas(choice: &Value, ready: &mut VecDeque<Event>) {
    if let Some(text) = stream::text(&choice["text"]) {
        ready.push_back(Event::Text(text));
    }
}
