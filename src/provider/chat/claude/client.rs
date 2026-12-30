use futures_util::StreamExt;
use serde_json::Value;

use crate::provider::backend::{Backend, Events, Inputs, Model, Price, Request};
use crate::provider::chat::claude::events::Blocks;
use crate::provider::chat::claude::wire;
use crate::provider::error::ProviderError;
use crate::provider::http::{self, stream};
use crate::provider::key::Key;

/// Anthropic's API root.
pub const BASE: &str = "https://api.anthropic.com/v1";

/// The API version every request names.
/// <https://docs.claude.com/en/api/versioning>
const VERSION: &str = "2023-06-01";

/// The context size of every current Claude model, for a model list that
/// names none.
const CONTEXT: u32 = 200_000;

/// A client for Anthropic's Messages API.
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

    /// Whether the Messages API wire body activates thinking for `request`.
    pub fn reasoning_active(&self, request: &Request) -> bool {
        wire::thinks_for(&request.model, request)
    }

    /// Whether the Messages API wire body activates thinking for `model` with
    /// `request`, shared with routed providers such as OpenRouter.
    pub(crate) fn thinks_for(model: &str, request: &Request) -> bool {
        wire::thinks_for(model, request)
    }

    fn signed(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        request
            .header("x-api-key", self.key.secret())
            .header("anthropic-version", VERSION)
    }
}

impl Backend for Client {
    async fn reply(&self, request: &Request) -> Result<Events, ProviderError> {
        let response = self
            .signed(self.http.post(format!("{}/messages", self.base))?)
            .json(&wire::body(request))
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
        let show_thinking = request.reasoning.is_some_and(|reasoning| reasoning.include);
        Ok(Events::new(stream::events(
            body,
            Blocks::new(show_thinking),
            request.model.clone(),
            self.key.clone(),
        )))
    }

    /// <https://docs.claude.com/en/api/models-list>
    async fn models(&self) -> Result<Vec<Model>, ProviderError> {
        let response = self
            .signed(self.http.get(format!("{}/models?limit=1000", self.base))?)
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
        let parsed: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        Ok(parsed["data"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .filter_map(|entry| {
                let id = entry["id"].as_str()?;
                Some(Model {
                    id: id.to_owned(),
                    name: entry["display_name"].as_str().unwrap_or(id).to_owned(),
                    context_length: entry["max_input_tokens"]
                        .as_u64()
                        .and_then(|tokens| u32::try_from(tokens).ok())
                        .unwrap_or(CONTEXT),
                    price: Price::default(),
                    inputs: Inputs {
                        image: true,
                        ..Inputs::default()
                    },
                    reasoning: false,
                })
            })
            .collect())
    }
}
