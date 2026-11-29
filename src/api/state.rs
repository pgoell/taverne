use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use tokio::sync::Notify;

use crate::api::error::{Code, Error};
use crate::prompt::build::chat_completion::message::Message;
use crate::provider::backend::{Backend, Inputs, Model};
use crate::provider::chat::compatible::Dialect;
use crate::provider::chat::connect::{Api, Client};
use crate::provider::error::ProviderError;
use crate::provider::key::{Key, Source};
use crate::store::characters::sites::Sites;
use crate::store::chats::Chats;
use crate::store::data_dir::DataDir;
use crate::store::data_dir::changes::Changes;
use crate::store::index::Index;
use crate::store::settings::file::Settings;
use crate::store::settings::secrets::{Secrets, Service};
use crate::store::settings::source::Source as Connection;

/// What every route works on: the data folder it reads and writes, and the API
/// root the model list comes from, which a test points at a server of its own.
#[derive(Clone, Debug)]
pub struct Shared {
    data: DataDir,
    chats: Arc<Chats>,
    index: Arc<Mutex<Option<Arc<Index>>>>,
    models: String,
    replies: Arc<Replies>,
    sites: Arc<Sites>,
    inputs: Arc<Mutex<Kept>>,
    changes: Changes,
    bases: Arc<HashMap<Api, String>>,
}

/// What the models of the provider whose list was read last take besides
/// text.
type Kept = (Option<Service>, HashMap<String, Inputs>);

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
            chats: Arc::new(Chats::new(data.clone())),
            changes: Changes::new(data.clone()),
            index: Arc::default(),
            replies: Arc::default(),
            data,
            models: models.into(),
            sites: Arc::default(),
            inputs: Arc::default(),
            bases: Arc::default(),
        }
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
    pub fn with_sites(mut self, sites: Sites) -> Self {
        self.sites = Arc::new(sites);
        self
    }

    /// The card sites a character is imported from by its URL.
    pub fn sites(&self) -> &Sites {
        &self.sites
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

    pub fn models(&self) -> &str {
        &self.models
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
            client: Client::new(api, key, base),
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
        kept.1
            .extend(found.iter().map(|model| (model.id.clone(), model.inputs)));
        Ok(found)
    }

    /// What `model` takes besides text, from the model list this server read
    /// last of the connected provider, which it reads once when it has read
    /// none. A model the list does not name takes text alone.
    pub(crate) async fn inputs(&self, model: &str) -> Result<Inputs, Error> {
        let service = Connection::read(&self.settings()?)
            .ok()
            .map(|source| source.service);
        let known = {
            let kept = self.inputs.lock().unwrap_or_else(PoisonError::into_inner);
            (kept.0.is_some() && kept.0 == service)
                .then(|| kept.1.get(model).copied().unwrap_or_default())
        };
        if let Some(inputs) = known {
            return Ok(inputs);
        }
        let found = self.fetch_models().await?;
        Ok(found
            .into_iter()
            .find(|found| found.id == model)
            .map(|found| found.inputs)
            .unwrap_or_default())
    }

    /// The replies under way, and the prompt each chat sent last.
    pub(crate) fn replies(&self) -> &Arc<Replies> {
        &self.replies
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

    /// The key in use for `service` and where it came from: its environment
    /// variable when it has one that holds a key, else the active key of
    /// `secrets.json`.
    pub(crate) fn key(&self, service: Service) -> Result<Option<(Key, Source)>, Error> {
        let secrets = self.secrets()?;
        Ok(picked(service, secrets.active(&service.name())))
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
        Service::Custom => Api::Compatible(Dialect::Custom),
        Service::OpenRouter | Service::Vllm | Service::NovelAi | Service::Horde => Api::OpenRouter,
    }
}

/// The key of `service`'s environment variable, else `stored`.
pub(crate) fn picked(service: Service, stored: Option<&str>) -> Option<(Key, Source)> {
    match service.var() {
        Some(var) => Key::pick(var, stored),
        None => {
            let stored = stored?.trim();
            (!stored.is_empty()).then(|| (Key::new(stored), Source::Stored))
        }
    }
}

/// The replies under way, at most one per chat, each with the signal that
/// stops it; and the prompt each chat sent last, which the next turn's prompt
/// is held against to find where the provider's cached prefix broke.
#[derive(Debug, Default)]
pub(crate) struct Replies {
    running: Mutex<HashMap<String, Arc<Notify>>>,
    sent: Mutex<HashMap<String, Vec<Message>>>,
}

impl Replies {
    /// Takes the chat `key` for one reply, and answers the signal that stops
    /// it, or `None` when a reply to that chat is under way already.
    pub(crate) fn start(&self, key: &str) -> Option<Arc<Notify>> {
        let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        if running.contains_key(key) {
            return None;
        }
        let stop = Arc::new(Notify::new());
        running.insert(key.to_owned(), Arc::clone(&stop));
        Some(stop)
    }

    /// Stops the reply under way to chat `key`, and answers whether there was
    /// one.
    pub(crate) fn stop(&self, key: &str) -> bool {
        let running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        running.get(key).map(|stop| stop.notify_one()).is_some()
    }

    /// Frees the chat `key` for the next reply.
    pub(crate) fn finish(&self, key: &str) {
        let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        running.remove(key);
    }

    /// The prompt chat `key` last sent to a provider that answered it.
    pub(crate) fn last_sent(&self, key: &str) -> Option<Vec<Message>> {
        let sent = self.sent.lock().unwrap_or_else(PoisonError::into_inner);
        sent.get(key).cloned()
    }

    /// Keeps `prompt` as the one chat `key` last sent to a provider that
    /// answered it.
    pub(crate) fn keep_sent(&self, key: &str, prompt: Vec<Message>) {
        let mut sent = self.sent.lock().unwrap_or_else(PoisonError::into_inner);
        sent.insert(key.to_owned(), prompt);
    }
}
