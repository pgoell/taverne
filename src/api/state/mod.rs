mod replies;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

pub(crate) use self::replies::{Busy, Replies, SentPrompt};
use crate::api::error::{Code, Error};
use crate::api::routes::provider::discover::jobs::DiscoverJobs;
use crate::extensions::script::quick_replies::Automatic;
use crate::extensions::script::run::Budget as ScriptBudget;
use crate::extensions::script::tools::Registered;
use crate::prompt::injection::vectors::settings::Source;
use crate::provider::backend::{Backend, Effort, Inputs, Model, Price, Request};
use crate::provider::chat::compatible::Dialect;
use crate::provider::chat::connect::{Api, Client};
use crate::provider::chat::openrouter::embeddings::Embeddings;
use crate::provider::chat::openrouter::oauth::Pending as OpenRouterOAuth;
use crate::provider::error::ProviderError;
use crate::provider::http;
use crate::provider::key::{Key, Source as KeySource};
use crate::store::characters::sites::Sites;
use crate::store::chats::Chats;
use crate::store::data_dir::DataDir;
use crate::store::data_dir::changes::Changes;
use crate::store::index::Index;
use crate::store::index::discover::DiscoverStore;
use crate::store::index::vectors::Vectors;
use crate::store::settings::file::Settings;
use crate::store::settings::profiles::source::Source as Connection;
use crate::store::settings::secrets::{Secrets, Service};

/// OpenAI's API root, where the `openai` source embeds unless the settings
/// name another endpoint.
const OPENAI: &str = "https://api.openai.com/v1";

/// Whether `url` is OpenAI's own API, the one place the OpenAI key is sent.
pub(crate) fn is_openai_host(url: &reqwest::Url) -> bool {
    url.scheme() == "https"
        && url.host_str() == Some("api.openai.com")
        && url.port_or_known_default() == Some(443)
}

/// What every route works on: the data folder it reads and writes, and the API
/// root the model list comes from, which a test points at a server of its own.
#[derive(Clone, Debug)]
pub struct Shared {
    data: DataDir,
    automatic: Arc<Automatic>,
    chats: Arc<Chats>,
    index: Arc<Mutex<Option<Arc<Index>>>>,
    vectors: Vectors,
    discover: DiscoverStore,
    models: String,
    replies: Arc<Replies>,
    tools: Arc<Registered>,
    sites: Arc<Sites>,
    inputs: Arc<Mutex<Kept>>,
    changes: Changes,
    bases: Arc<HashMap<Api, String>>,
    discover_jobs: Arc<DiscoverJobs>,
    openrouter_oauth: Arc<OpenRouterOAuth>,
    outbound: http::Policy,
    max_upload_bytes: Option<usize>,
    script_budget: ScriptBudget,
    key_env: Option<Arc<HashMap<String, Key>>>,
}

/// Cached capabilities and pricing of one model from the last model list read.
#[derive(Clone, Copy, Debug, Default)]
struct CachedModel {
    inputs: Inputs,
    reasoning: bool,
    price: Price,
}

/// What the models of the provider whose list was read last take besides
/// text, whether the provider advertised reasoning support, and their prices.
type Kept = (Option<Service>, HashMap<String, CachedModel>);

/// A client for the provider the settings connect to.
pub(crate) struct Connected {
    pub client: Client,
    pub service: Service,
}

impl Shared {
    /// `models` is the provider's API root, OpenRouter's
    /// [`crate::provider::chat::openrouter::client::BASE`] for the real one.
    pub fn new(data: DataDir, models: impl Into<String>) -> Self {
        Self {
            automatic: Arc::default(),
            chats: Arc::new(Chats::new(data.clone())),
            changes: Changes::new(data.clone()),
            index: Arc::default(),
            vectors: Vectors::new(&data),
            discover: DiscoverStore::new(&data),
            replies: Arc::default(),
            data,
            models: models.into(),
            sites: Arc::default(),
            inputs: Arc::default(),
            bases: Arc::default(),
            tools: Arc::default(),
            discover_jobs: Arc::default(),
            openrouter_oauth: Arc::default(),
            outbound: http::Policy::from_env(),
            max_upload_bytes: None,
            script_budget: ScriptBudget::default(),
            key_env: None,
        }
    }

    /// The same state, capping individual uploads and card URL downloads to at
    /// most `bytes`.
    #[must_use]
    pub fn with_max_upload_bytes(mut self, bytes: usize) -> Self {
        self.max_upload_bytes = Some(bytes);
        let sites = Arc::make_mut(&mut self.sites);
        *sites = sites.clone().with_max_download(bytes);
        self
    }

    /// The configured upload size cap in bytes, or `None` for per-route
    /// defaults.
    pub fn max_upload_bytes(&self) -> Option<usize> {
        self.max_upload_bytes
    }

    /// The same state, allowing at most `max` concurrent reply or script runs
    /// across all chats.
    #[must_use]
    pub fn with_max_concurrent_replies(mut self, max: usize) -> Self {
        self.replies = Arc::new(Replies::with_max_concurrent(Some(max)));
        self
    }

    /// The same state, capping each STscript run at `steps` command steps.
    #[must_use]
    pub fn with_max_script_steps(mut self, steps: usize) -> Self {
        self.script_budget.max_steps = steps;
        self
    }

    /// The same state, capping each STscript run's active (non-suspended)
    /// execution time to `timeout`.
    #[must_use]
    pub fn with_script_timeout(mut self, timeout: Duration) -> Self {
        self.script_budget.timeout = Some(timeout);
        self
    }

    /// Execution step and timeout budgets applied to STscript runs.
    pub fn script_budget(&self) -> ScriptBudget {
        self.script_budget
    }

    /// The same state, expiring pending OpenRouter OAuth PKCE sessions after
    /// `ttl`, which a test uses to exercise expiration without waiting.
    #[must_use]
    pub fn with_oauth_ttl(mut self, ttl: Duration) -> Self {
        self.openrouter_oauth = Arc::new(OpenRouterOAuth::new(ttl));
        self
    }

    /// The same state, reading provider keys from `vars` instead of the
    /// process environment, so a test can set or hide one without mutating it.
    #[must_use]
    pub fn with_key_env<const N: usize>(mut self, vars: [(&str, Key); N]) -> Self {
        let vars = vars.map(|(var, key)| (var.to_owned(), key));
        self.key_env = Some(Arc::new(HashMap::from(vars)));
        self
    }

    /// The same state, enforcing `policy` on outbound HTTP requests so a test
    /// can exercise private-network blocking without mutating the environment.
    #[must_use]
    pub fn with_outbound_policy(mut self, policy: http::Policy) -> Self {
        self.outbound = policy;
        let mut sites = Sites::with_policy(policy);
        if let Some(cap) = self.max_upload_bytes {
            sites = sites.with_max_download(cap);
        }
        self.sites = Arc::new(sites);
        self
    }

    /// The outbound HTTP policy this server enforces.
    pub fn outbound_policy(&self) -> http::Policy {
        self.outbound
    }
    /// The same state, sending requests for `api` to `base`, which a test
    /// points at a server of its own.
    #[must_use]
    pub fn with_base(mut self, api: Api, base: impl Into<String>) -> Self {
        Arc::make_mut(&mut self.bases).insert(api, base.into());
        self
    }

    /// The same state, fetching cards from `sites`, which a test points at a
    /// server of its own.
    #[must_use]
    pub fn with_sites(mut self, mut sites: Sites) -> Self {
        if let Some(cap) = self.max_upload_bytes {
            sites = sites.with_max_download(cap);
        }
        self.sites = Arc::new(sites);
        self
    }

    /// The same state, running in sole-writer mode without filesystem watching:
    /// mutations through this server announce changes directly and [`Index`]
    /// skips redundant directory scans when clean.
    #[must_use]
    pub fn without_watch(mut self) -> Self {
        self.data.set_sole_writer();
        self.changes = Changes::without_watch(self.data.clone());
        self
    }

    /// The card sites a character is imported from by its URL.
    pub fn sites(&self) -> &Sites {
        &self.sites
    }

    /// What the automatic quick reply runs keep for this server: which chats
    /// hold them off while a quick reply runs, and whether the startup run
    /// has happened.
    pub(crate) fn quick_replies(&self) -> &Automatic {
        &self.automatic
    }

    /// What changes in the data folder, one feed for every reader.
    pub fn changes(&self) -> &Changes {
        &self.changes
    }

    pub fn data(&self) -> &DataDir {
        &self.data
    }

    /// The chats of the data folder, one store for every route, so that
    /// backups are throttled across requests.
    pub fn chats(&self) -> &Chats {
        &self.chats
    }

    /// The index of the data folder, one for every route. It is opened, and
    /// built when it is missing, by the first route that asks for it, so a
    /// server whose routes never list anything never writes one.
    pub fn index(&self) -> Result<Arc<Index>, Error> {
        let mut held = self.index.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(index) = held.as_ref() {
            return Ok(Arc::clone(index));
        }
        let index = Arc::new(Index::open(self.data.clone())?);
        *held = Some(Arc::clone(&index));
        Ok(index)
    }

    pub(crate) fn vectors(&self) -> &Vectors {
        &self.vectors
    }

    pub(crate) fn discover_store(&self) -> &DiscoverStore {
        &self.discover
    }

    pub fn models(&self) -> &str {
        &self.models
    }

    /// The API root used for OpenRouter requests, honoring a test override on
    /// [`Api::OpenRouter`] or [`Self::models`].
    pub(crate) fn openrouter_base(&self) -> &str {
        self.bases
            .get(&Api::OpenRouter)
            .map(String::as_str)
            .unwrap_or(&self.models)
    }

    /// Pending OpenRouter OAuth PKCE sessions kept server-side.
    pub(crate) fn openrouter_oauth(&self) -> &OpenRouterOAuth {
        &self.openrouter_oauth
    }

    /// A client for the provider the settings connect to, with the key in
    /// use for it.
    pub(crate) fn connect(&self, settings: &Settings) -> Result<Connected, Error> {
        let source = Connection::read(settings).map_err(|slug| {
            Error::new(
                Code::BadRequest,
                format!("taverne cannot send to the chat completion source {slug:?}: pick another provider"),
            )
        })?;
        let api = api_of(source.service);
        let key = match self.key(source.service)? {
            Some((key, _)) => key,
            None if !api.needs_key() => Key::new(""),
            None => {
                return Err(match source.service.var() {
                    Some(var) => ProviderError::NoKey {
                        var: var.to_owned(),
                    },
                    None => ProviderError::NoProviderKey {
                        provider: source.service.slug().to_owned(),
                    },
                }
                .into());
            }
        };
        let base = match (self.bases.get(&api), api) {
            (Some(base), _) => base.clone(),
            (None, Api::OpenRouter) => self.models.clone(),
            (None, Api::Compatible(Dialect::Custom)) => source.url.clone().ok_or_else(|| {
                Error::new(
                    Code::BadRequest,
                    "no custom server URL is set: give one in the connection settings",
                )
            })?,
            (None, api) => api.base().to_owned(),
        };
        Ok(Connected {
            client: Client::new(api, key, base).with_policy(self.outbound),
            service: source.service,
        })
    }

    /// The models the connected provider offers, read afresh, and kept to
    /// answer [`Self::inputs`] with.
    pub(crate) async fn fetch_models(&self) -> Result<Vec<Model>, Error> {
        let connected = self.connect(&self.settings()?)?;
        let found = connected.client.models().await?;
        let mut kept = self.inputs.lock().unwrap_or_else(PoisonError::into_inner);
        kept.0 = Some(connected.service);
        kept.1.clear();
        kept.1.extend(found.iter().map(|model| {
            (
                model.id.clone(),
                CachedModel {
                    inputs: model.inputs,
                    reasoning: model.reasoning,
                    price: model.price,
                },
            )
        }));
        Ok(found)
    }

    /// What the cached model list for the connected provider knows of `model`,
    /// or `None` when no list has been read for the connected provider yet.
    fn cached_model(&self, settings: &Settings, model: &str) -> Option<CachedModel> {
        let service = Connection::read(settings).ok().map(|source| source.service);
        let kept = self.inputs.lock().unwrap_or_else(PoisonError::into_inner);
        (kept.0.is_some() && kept.0 == service)
            .then(|| kept.1.get(model).copied().unwrap_or_default())
    }

    /// What `model` takes besides text, from the model list this server read
    /// last of the connected provider, which it reads once when it has read
    /// none. A model the list does not name takes text alone.
    pub(crate) async fn inputs(&self, model: &str) -> Result<Inputs, Error> {
        let settings = self.settings()?;
        if let Some(cached) = self.cached_model(&settings, model) {
            return Ok(cached.inputs);
        }
        let found = self.fetch_models().await?;
        Ok(found
            .into_iter()
            .find(|found| found.id == model)
            .map(|found| found.inputs)
            .unwrap_or_default())
    }

    /// Cached per-token pricing for `model` on the connected provider, when
    /// known from the last model list read.
    pub(crate) fn cached_price(&self, settings: &Settings, model: &str) -> Option<Price> {
        self.cached_model(settings, model)
            .map(|cached| cached.price)
    }

    /// Whether reasoning is active for `request` on `client`, combining the
    /// backend's wire and family rules with any cached provider model capability.
    pub(crate) fn reasoning_active(&self, client: &Client, request: &Request) -> bool {
        if client.reasoning_active(request) {
            return true;
        }
        if request.reasoning.and_then(|r| r.effort) == Some(Effort::None) {
            return false;
        }
        self.settings()
            .ok()
            .and_then(|settings| self.cached_model(&settings, &request.model))
            .is_some_and(|cached| cached.reasoning)
    }

    /// The replies under way, and the prompt each chat sent last.
    pub(crate) fn replies(&self) -> &Arc<Replies> {
        &self.replies
    }

    /// The tools scripts registered, which last as long as the server runs.
    pub fn tools(&self) -> &Registered {
        &self.tools
    }

    /// Background embedding and AI retagging job state for the Discover deck.
    pub(crate) fn discover_jobs(&self) -> &Arc<DiscoverJobs> {
        &self.discover_jobs
    }

    /// The settings as the file holds them, or none set when the data folder
    /// has no `settings.json` yet, as a folder SillyTavern never ran on has not.
    pub(crate) fn settings(&self) -> Result<Settings, Error> {
        Ok(Settings::read_or_new(&self.data)?)
    }

    /// The keys of the data folder's `secrets.json`.
    pub(crate) fn secrets(&self) -> Result<Secrets, Error> {
        Ok(Secrets::read(&self.data)?)
    }

    /// The client that embeds for `source`, with the key that source sends.
    ///
    /// OpenAI's own API root stands in for the `openai` source unless the
    /// settings name another endpoint, which is where SillyTavern's
    /// `getEmbeddingsEndpoint` sends it. Only OpenAI's origin gets its key.
    pub(crate) fn embeddings(&self, source: &Source) -> Result<Embeddings, String> {
        let key = |service| self.key(service).map_err(|error| error.to_string());
        match source {
            Source::OpenRouter { model } => {
                let (key, _) = key(Service::OpenRouter)?.ok_or("no OpenRouter key is set")?;
                Ok(Embeddings::new(self.models(), Some(key), model)
                    .with_policy(self.outbound)
                    .on_openrouter())
            }
            Source::OpenAi { model, url } => {
                let base = url.as_deref().map_or_else(|| OPENAI.to_owned(), versioned);
                let key = if reqwest::Url::parse(&base).is_ok_and(|url| is_openai_host(&url)) {
                    Some(key(Service::OpenAi)?.ok_or("no OpenAI key is set")?.0)
                } else {
                    None
                };
                Ok(Embeddings::new(base, key, model).with_policy(self.outbound))
            }
            Source::Vllm { model, url } if !url.is_empty() => {
                let key = key(Service::Vllm)?.map(|(key, _)| key);
                Ok(Embeddings::new(versioned(url), key, model).with_policy(self.outbound))
            }
            Source::Vllm { .. } => Err("the vLLM source names no endpoint".to_owned()),
            Source::Other(name) => Err(format!("taverne cannot embed with the {name:?} source")),
        }
    }

    /// The key in use for `service` and where it came from: its environment
    /// variable when it has one that holds a key, else the active key of
    /// `secrets.json`.
    pub(crate) fn key(&self, service: Service) -> Result<Option<(Key, KeySource)>, Error> {
        let secrets = self.secrets()?;
        Ok(self.pick_service(service, secrets.active(&service.name())))
    }

    pub(crate) fn pick_service(
        &self,
        service: Service,
        stored: Option<&str>,
    ) -> Option<(Key, KeySource)> {
        match service.var() {
            Some(var) => self.pick_key(var, stored),
            None => Key::pick_from(None, stored),
        }
    }

    pub(crate) fn pick_key(&self, var: &str, stored: Option<&str>) -> Option<(Key, KeySource)> {
        match &self.key_env {
            Some(vars) => Key::pick_from(vars.get(var).cloned(), stored),
            None => Key::pick(var, stored),
        }
    }
}

/// The client API a chat completion provider speaks.
fn api_of(service: Service) -> Api {
    match service {
        Service::Claude => Api::Claude,
        Service::MakerSuite => Api::Gemini,
        Service::OpenAi => Api::Compatible(Dialect::OpenAi),
        Service::MistralAi => Api::Compatible(Dialect::Mistral),
        Service::Cohere => Api::Compatible(Dialect::Cohere),
        Service::Perplexity => Api::Compatible(Dialect::Perplexity),
        Service::Groq => Api::Compatible(Dialect::Groq),
        Service::DeepSeek => Api::Compatible(Dialect::DeepSeek),
        Service::XAi => Api::Compatible(Dialect::XAi),
        Service::SubQ => Api::Compatible(Dialect::SubQ),
        Service::Custom => Api::Compatible(Dialect::Custom),
        Service::OpenRouter | Service::Vllm | Service::NovelAi | Service::Horde => Api::OpenRouter,
    }
}

/// An endpoint's root as the settings hold it, `http://host:port`, with the
/// `/v1` OpenAI's API sits under.
fn versioned(url: &str) -> String {
    let trimmed = url.trim_end_matches('/');
    if trimmed.ends_with("/v1") {
        trimmed.to_owned()
    } else {
        format!("{trimmed}/v1")
    }
}

#[test]
fn the_openai_key_requires_the_default_https_port() {
    let allowed = |url| is_openai_host(&reqwest::Url::parse(url).unwrap());
    assert!(allowed(OPENAI));
    assert!(allowed("https://api.openai.com:443/v1"));
    assert!(!allowed("https://api.openai.com:8443/v1"));
}
