use crate::provider::backend::{Backend, Events, Model, Request};
use crate::provider::chat::compatible::{self, Dialect};
use crate::provider::chat::{claude, gemini, openrouter};
use crate::provider::error::ProviderError;
use crate::provider::http;
use crate::provider::key::Key;

/// A chat provider taverne speaks to directly.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Api {
    OpenRouter,
    Claude,
    /// Google AI Studio.
    Gemini,
    /// One of the APIs that speak OpenAI's shape.
    Compatible(Dialect),
}

impl Api {
    /// The API root requests go to, empty for a custom server, whose URL the
    /// settings hold.
    pub fn base(self) -> &'static str {
        match self {
            Self::OpenRouter => openrouter::client::BASE,
            Self::Claude => claude::client::BASE,
            Self::Gemini => gemini::client::BASE,
            Self::Compatible(dialect) => dialect.base(),
        }
    }

    /// Whether the provider takes a request with no key, as a server of the
    /// user's own may.
    pub fn needs_key(self) -> bool {
        self != Self::Compatible(Dialect::Custom)
    }
}

/// A client for whichever provider a connection names.
#[derive(Clone)]
pub enum Client {
    OpenRouter(openrouter::client::Client),
    Claude(claude::client::Client),
    Gemini(gemini::client::Client),
    Compatible(compatible::Client),
}

impl Client {
    /// A client for `api` at `base`, its API root.
    pub fn new(api: Api, key: Key, base: impl Into<String>) -> Self {
        match api {
            Api::OpenRouter => Self::OpenRouter(openrouter::client::Client::new(key, base)),
            Api::Claude => Self::Claude(claude::client::Client::new(key, base)),
            Api::Gemini => Self::Gemini(gemini::client::Client::new(key, base)),
            Api::Compatible(dialect) => {
                Self::Compatible(compatible::Client::new(dialect, key, base))
            }
        }
    }

    /// The same client, enforcing `policy` on outbound requests.
    #[must_use]
    pub fn with_policy(self, policy: http::Policy) -> Self {
        match self {
            Self::OpenRouter(client) => Self::OpenRouter(client.with_policy(policy)),
            Self::Claude(client) => Self::Claude(client.with_policy(policy)),
            Self::Gemini(client) => Self::Gemini(client.with_policy(policy)),
            Self::Compatible(client) => Self::Compatible(client.with_policy(policy)),
        }
    }

    /// Whether this backend's wire format activates reasoning for `request`.
    pub fn reasoning_active(&self, request: &Request) -> bool {
        match self {
            Self::OpenRouter(client) => client.reasoning_active(request),
            Self::Claude(client) => client.reasoning_active(request),
            Self::Gemini(client) => client.reasoning_active(request),
            Self::Compatible(client) => client.reasoning_active(request),
        }
    }
}

impl Backend for Client {
    async fn reply(&self, request: &Request) -> Result<Events, ProviderError> {
        match self {
            Self::OpenRouter(client) => client.reply(request).await,
            Self::Claude(client) => client.reply(request).await,
            Self::Gemini(client) => client.reply(request).await,
            Self::Compatible(client) => client.reply(request).await,
        }
    }

    async fn models(&self) -> Result<Vec<Model>, ProviderError> {
        match self {
            Self::OpenRouter(client) => client.models().await,
            Self::Claude(client) => client.models().await,
            Self::Gemini(client) => client.models().await,
            Self::Compatible(client) => client.models().await,
        }
    }
}
