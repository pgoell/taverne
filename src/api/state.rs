use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use tokio::sync::Notify;

use crate::api::error::Error;
use crate::extensions::script::quick_replies::Automatic;
use crate::extensions::script::run::effect::Answers;
use crate::extensions::script::tools::Registered;
use crate::prompt::build::chat_completion::message::Message;
use crate::prompt::injection::vectors::settings::Source;
use crate::provider::backend::{Backend, Inputs, Model};
use crate::provider::error::ProviderError;
use crate::provider::key::{Key, Source as KeySource};
use crate::provider::openrouter::client::{Client, KEY_VAR};
use crate::provider::openrouter::embeddings::Embeddings;
use crate::store::characters::sites::Sites;
use crate::store::chats::Chats;
use crate::store::data_dir::DataDir;
use crate::store::data_dir::changes::Changes;
use crate::store::index::Index;
use crate::store::settings::file::Settings;
use crate::store::settings::secrets::{Secrets, Service};

/// OpenAI's API root, where the `openai` source embeds unless the settings
/// name another endpoint.
const OPENAI: &str = "https://api.openai.com/v1";

/// What every route works on: the data folder it reads and writes, and the API
/// root the model list comes from, which a test points at a server of its own.
#[derive(Clone, Debug)]
pub struct Shared {
    data: DataDir,
    automatic: Arc<Automatic>,
    chats: Arc<Chats>,
    index: Arc<Mutex<Option<Arc<Index>>>>,
    models: String,
    replies: Arc<Replies>,
    tools: Arc<Registered>,
    sites: Arc<Sites>,
    inputs: Arc<Mutex<HashMap<String, Inputs>>>,
    changes: Changes,
}

impl Shared {
    /// `models` is the provider's API root, OpenRouter's
    /// [`crate::provider::openrouter::client::BASE`] for the real one.
    pub fn new(data: DataDir, models: impl Into<String>) -> Self {
        Self {
            automatic: Arc::default(),
            chats: Arc::new(Chats::new(data.clone())),
            changes: Changes::new(data.clone()),
            index: Arc::default(),
            replies: Arc::default(),
            data,
            models: models.into(),
            sites: Arc::default(),
            inputs: Arc::default(),
            tools: Arc::default(),
        }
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

    pub fn models(&self) -> &str {
        &self.models
    }

    /// The models the provider offers, read afresh, and kept to answer
    /// [`Self::inputs`] with.
    pub(crate) async fn fetch_models(&self) -> Result<Vec<Model>, Error> {
        let (key, _) = self
            .key(Service::OpenRouter)?
            .ok_or_else(|| ProviderError::NoKey {
                var: KEY_VAR.to_owned(),
            })?;
        let found = Client::new(key, self.models()).models().await?;
        let mut kept = self.inputs.lock().unwrap_or_else(PoisonError::into_inner);
        kept.clear();
        kept.extend(found.iter().map(|model| (model.id.clone(), model.inputs)));
        Ok(found)
    }

    /// What `model` takes besides text, from the model list this server read
    /// last, which it reads once when it has read none. A model the list does
    /// not name takes text alone.
    pub(crate) async fn inputs(&self, model: &str) -> Result<Inputs, Error> {
        let known = {
            let kept = self.inputs.lock().unwrap_or_else(PoisonError::into_inner);
            (!kept.is_empty()).then(|| kept.get(model).copied().unwrap_or_default())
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

    /// The tools scripts registered, which last as long as the server runs.
    pub fn tools(&self) -> &Registered {
        &self.tools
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
    /// `getEmbeddingsEndpoint` sends it.
    pub(crate) fn embeddings(&self, source: &Source) -> Result<Embeddings, String> {
        let key = |service| self.key(service).map_err(|error| error.to_string());
        match source {
            Source::OpenRouter { model } => {
                let (key, _) = key(Service::OpenRouter)?.ok_or("no OpenRouter key is set")?;
                Ok(Embeddings::new(self.models(), Some(key), model).on_openrouter())
            }
            Source::OpenAi { model, url } => {
                let (key, _) = key(Service::OpenAi)?.ok_or("no OpenAI key is set")?;
                let base = url.as_deref().map_or_else(|| OPENAI.to_owned(), versioned);
                Ok(Embeddings::new(base, Some(key), model))
            }
            Source::Vllm { model, url } if !url.is_empty() => {
                let key = key(Service::Vllm)?.map(|(key, _)| key);
                Ok(Embeddings::new(versioned(url), key, model))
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
        Ok(picked(service, secrets.active(&service.name())))
    }
}

/// The key of `service`'s environment variable, else `stored`.
pub(crate) fn picked(service: Service, stored: Option<&str>) -> Option<(Key, KeySource)> {
    match service.var() {
        Some(var) => Key::pick(var, stored),
        None => {
            let stored = stored?.trim();
            (!stored.is_empty()).then(|| (Key::new(stored), KeySource::Stored))
        }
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

/// The replies under way, at most one per chat, each with the signal that
/// stops it; the prompt each chat sent last, which the next turn's prompt is
/// held against to find where the provider's cached prefix broke; and where a
/// running script's suspended effects take their answers from.
#[derive(Debug, Default)]
pub(crate) struct Replies {
    running: Mutex<HashMap<String, Arc<Notify>>>,
    sent: Mutex<HashMap<String, Vec<Message>>>,
    asking: Mutex<HashMap<String, Arc<Answers>>>,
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

    /// Frees the chat `key` for the next reply, and drops where a script
    /// that ran in it read its answers.
    pub(crate) fn finish(&self, key: &str) {
        let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        running.remove(key);
        let mut asking = self.asking.lock().unwrap_or_else(PoisonError::into_inner);
        asking.remove(key);
    }

    /// Takes `answers` as where the script running in chat `key` reads the
    /// answers to its effects, until [`Self::finish`] frees the chat.
    pub(crate) fn asking(&self, key: &str, answers: Arc<Answers>) {
        let mut asking = self.asking.lock().unwrap_or_else(PoisonError::into_inner);
        asking.insert(key.to_owned(), answers);
    }

    /// Hands `value` to the effect that carries `ticket` in the script
    /// running in chat `key`, and answers whether one was waiting for it.
    ///
    /// An answer to an effect the run has moved past, or to a chat running no
    /// script, is dropped rather than given to the wrong step.
    pub(crate) fn answer(&self, key: &str, ticket: u64, value: String) -> bool {
        let asking = self.asking.lock().unwrap_or_else(PoisonError::into_inner);
        asking
            .get(key)
            .is_some_and(|answers| answers.answer(ticket, value))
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
