use serde_json::{Value, json};

use crate::provider::chat::openrouter::client::REFERER;
use crate::provider::error::ProviderError;
use crate::provider::http;
use crate::provider::key::Key;

/// How many texts one request embeds at most. OpenAI takes up to 2048 inputs
/// a request; a smaller batch keeps each request well under any provider's
/// body limit.
/// <https://platform.openai.com/docs/api-reference/embeddings/create>
const BATCH: usize = 64;

/// A client for an embeddings endpoint in OpenAI's shape: OpenRouter's, or
/// any OpenAI-style server's, which all take `{model, input}` at
/// `<base>/embeddings` and answer `data[].embedding`.
/// <https://openrouter.ai/docs/api-reference/embeddings>
#[derive(Clone, Debug)]
pub struct Embeddings {
    http: http::Client,
    base: String,
    key: Option<Key>,
    model: String,
    /// Whether the requests name taverne to OpenRouter, which only OpenRouter
    /// reads.
    named: bool,
}

impl Embeddings {
    /// `base` is the API root, as for the chat client. A server on the same
    /// machine usually asks for no key.
    pub fn new(base: impl Into<String>, key: Option<Key>, model: impl Into<String>) -> Self {
        Self {
            http: http::Client::from_env(),
            base: base.into(),
            key,
            model: model.into(),
            named: false,
        }
    }

    /// The same client, enforcing `policy` on outbound requests.
    #[must_use]
    pub fn with_policy(mut self, policy: http::Policy) -> Self {
        self.http = http::Client::with_policy(policy);
        self
    }

    /// The same client, naming taverne in the referer and title headers
    /// OpenRouter lists on the account's activity page, as the chat client
    /// does.
    #[must_use]
    pub fn on_openrouter(mut self) -> Self {
        self.named = true;
        self
    }

    pub fn model(&self) -> &str {
        &self.model
    }

    /// One embedding for each of `texts`, in their order.
    pub async fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, ProviderError> {
        let mut out = Vec::with_capacity(texts.len());
        for batch in texts.chunks(BATCH) {
            out.extend(self.batch(batch).await?);
        }
        Ok(out)
    }

    async fn batch(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, ProviderError> {
        let mut request = self
            .http
            .post(format!("{}/embeddings", self.base))?
            .json(&json!({"model": self.model, "input": texts}));
        if self.named {
            request = request
                .header("HTTP-Referer", REFERER)
                .header("X-Title", crate::NAME);
        }
        if let Some(key) = &self.key {
            request = request.header("Authorization", key.bearer());
        }
        let response = request.send().await?;
        let status = response.status();
        let body = response.text().await?;
        let key = self.key.clone().unwrap_or_else(|| Key::new(""));
        if !status.is_success() {
            return Err(ProviderError::from_api(
                Some(status.as_u16()),
                &body,
                &self.model,
                &key,
            ));
        }
        let parsed: Value =
            serde_json::from_str(&body).map_err(|error| ProviderError::Protocol {
                detail: error.to_string(),
            })?;
        if parsed.get("error").is_some() {
            return Err(ProviderError::from_api(None, &body, &self.model, &key));
        }
        vectors(&parsed, texts.len())
    }
}

/// The embeddings of a response, put back in the order of the inputs by each
/// one's `index`.
fn vectors(parsed: &Value, wanted: usize) -> Result<Vec<Vec<f32>>, ProviderError> {
    let protocol = |detail: &str| ProviderError::Protocol {
        detail: detail.to_owned(),
    };
    let data = parsed["data"]
        .as_array()
        .ok_or_else(|| protocol("the answer holds no data"))?;
    let mut out = vec![None; wanted];
    for (position, item) in data.iter().enumerate() {
        let index = item["index"]
            .as_u64()
            .and_then(|index| usize::try_from(index).ok())
            .unwrap_or(position);
        let embedding = item["embedding"]
            .as_array()
            .ok_or_else(|| protocol("an embedding is no list of numbers"))?
            .iter()
            .map(|value| value.as_f64().map(|number| number as f32))
            .collect::<Option<Vec<f32>>>()
            .ok_or_else(|| protocol("an embedding is no list of numbers"))?;
        let slot = out
            .get_mut(index)
            .ok_or_else(|| protocol("an embedding answers no input"))?;
        *slot = Some(embedding);
    }
    out.into_iter()
        .map(|found| found.ok_or_else(|| protocol("an input got no embedding")))
        .collect()
}
