use serde_json::Value;

use crate::provider::key::Key;

/// What went wrong talking to a provider, and what to do about it. No variant
/// holds the API key: text that came back from the provider has the key taken
/// out of it first.
#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    #[error("no API key: set one from the frontend or in the {var} environment variable")]
    NoKey { var: String },
    #[error("no API key for {provider}: set one in the connection settings")]
    NoProviderKey { provider: String },
    #[error("no model is chosen: pick one from the model list")]
    NoModel,
    #[error("the provider rejected the API key: check the key you set")]
    BadKey,
    #[error("the account has no credit left: add credit with the provider")]
    NoCredit,
    #[error("the provider is rate limiting: wait, then send the message again")]
    RateLimit,
    #[error("the model {model} is gone: pick another one from the model list")]
    ModelGone { model: String },
    #[error(
        "the provider refused the content ({}): change the prompt",
        listed(reasons)
    )]
    Refused { reasons: Vec<String> },
    #[error("the provider rejected the request: {message}")]
    BadRequest { message: String },
    #[error("the provider failed{}: {message}", status(*code))]
    Upstream { code: Option<u16>, message: String },
    #[error("the request to the provider failed: {0}")]
    Transport(#[from] reqwest::Error),
    #[error("the outbound request was blocked: {0}")]
    Blocked(#[from] crate::provider::http::Blocked),
    #[error("the provider's reply was not understood: {detail}")]
    Protocol { detail: String },
}

impl ProviderError {
    /// Reads the `error` object a provider sends, in a failed response or in a
    /// chunk of a reply that had already started, where `http` is `None`.
    /// `model` is the model the request named, and empty when it named none.
    /// <https://openrouter.ai/docs/api-reference/errors>
    pub(crate) fn from_api(http: Option<u16>, body: &str, model: &str, key: &Key) -> Self {
        let parsed: Value = serde_json::from_str(body).unwrap_or(Value::Null);
        let error = &parsed["error"];
        let message = key.redact(error["message"].as_str().unwrap_or(body).trim());
        let code = error["code"]
            .as_u64()
            .and_then(|code| u16::try_from(code).ok())
            .or(http);
        let gone = || Self::ModelGone {
            model: model.to_owned(),
        };
        let named_model = !model.is_empty();
        match code {
            Some(400) if named_model && missing_model(&message) => gone(),
            Some(400) => Self::BadRequest { message },
            Some(401) => Self::BadKey,
            Some(402) => Self::NoCredit,
            Some(403) => Self::Refused {
                reasons: flags(&error["metadata"]["reasons"]),
            },
            Some(404) if named_model => gone(),
            Some(429) => Self::RateLimit,
            _ => Self::Upstream { code, message },
        }
    }
}

/// OpenRouter answers 400 for a model that no provider serves any more, and
/// says so only in the message.
/// <https://openrouter.ai/docs/api-reference/errors>
fn missing_model(message: &str) -> bool {
    let message = message.to_lowercase();
    message.contains("not a valid model")
        || (message.contains("model") && message.contains("not found"))
}

fn flags(reasons: &Value) -> Vec<String> {
    reasons
        .as_array()
        .map(|reasons| {
            reasons
                .iter()
                .filter_map(|reason| reason.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

fn listed(reasons: &[String]) -> String {
    if reasons.is_empty() {
        return "no reason given".to_owned();
    }
    reasons.join(", ")
}

fn status(code: Option<u16>) -> String {
    code.map_or(String::new(), |code| format!(" with status {code}"))
}
