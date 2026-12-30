use futures_util::StreamExt;
use serde_json::Value;

use crate::provider::backend::{Backend, Events, Inputs, Model, Price, Request};
use crate::provider::chat::gemini::events::Candidate;
use crate::provider::chat::gemini::wire;
use crate::provider::error::ProviderError;
use crate::provider::http::{self, stream};
use crate::provider::key::Key;

/// Google AI Studio's API root, at the version SillyTavern sends to.
pub const BASE: &str = "https://generativelanguage.googleapis.com/v1beta";

/// A client for Google AI Studio's Gemini API. The key goes in a header of
/// its own, so it is never part of a URL a log could show.
/// <https://ai.google.dev/gemini-api/docs/api-key>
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

    /// Whether the Gemini wire body activates thinking for `request`.
    pub fn reasoning_active(&self, request: &Request) -> bool {
        wire::thinks_for(&request.model, request)
    }

    /// Whether the Gemini wire body activates thinking for `model` with
    /// `request`, shared with routed providers such as OpenRouter.
    pub(crate) fn thinks_for(model: &str, request: &Request) -> bool {
        wire::thinks_for(model, request)
    }

    fn signed(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        request.header("x-goog-api-key", self.key.secret())
    }
}

impl Backend for Client {
    /// <https://ai.google.dev/api/generate-content#method:-models.streamgeneratecontent>
    async fn reply(&self, request: &Request) -> Result<Events, ProviderError> {
        let url = format!(
            "{}/models/{}:streamGenerateContent?alt=sse",
            self.base, request.model
        );
        let response = self
            .signed(self.http.post(url)?)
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
        let show_thoughts = request.reasoning.is_some_and(|reasoning| reasoning.include);
        Ok(Events::new(stream::events(
            body,
            Candidate::new(show_thoughts),
            request.model.clone(),
            self.key.clone(),
        )))
    }

    /// The models that generate content.
    /// <https://ai.google.dev/api/models#method:-models.list>
    async fn models(&self) -> Result<Vec<Model>, ProviderError> {
        let response = self
            .signed(
                self.http
                    .get(format!("{}/models?pageSize=1000", self.base))?,
            )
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
        Ok(parsed["models"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .filter(|entry| {
                entry["supportedGenerationMethods"]
                    .as_array()
                    .is_some_and(|methods| methods.iter().any(|method| method == "generateContent"))
            })
            .filter_map(|entry| {
                let id = entry["name"].as_str()?;
                let id = id.strip_prefix("models/").unwrap_or(id);
                let tokens = |field: &str| entry[field].as_u64().unwrap_or_default();
                let gemini = id.starts_with("gemini");
                Some(Model {
                    id: id.to_owned(),
                    name: entry["displayName"].as_str().unwrap_or(id).to_owned(),
                    context_length: u32::try_from(
                        tokens("inputTokenLimit") + tokens("outputTokenLimit"),
                    )
                    .unwrap_or(u32::MAX),
                    price: Price::default(),
                    inputs: Inputs {
                        image: gemini,
                        video: gemini,
                        audio: gemini,
                    },
                    reasoning: false,
                })
            })
            .collect())
    }
}
