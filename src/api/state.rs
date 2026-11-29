use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use tokio::sync::Notify;

use crate::api::error::Error;
use crate::prompt::build::chat_completion::message::Message;
use crate::provider::backend::{Backend, Inputs, Model};
use crate::provider::error::ProviderError;
use crate::provider::key::{Key, Source};
use crate::provider::openrouter::client::{Client, KEY_VAR};
use crate::store::characters::sites::Sites;
use crate::store::chats::Chats;
use crate::store::data_dir::DataDir;
use crate::store::index::Index;
use crate::store::settings::file::Settings;
use crate::store::settings::secrets::{Secrets, Service};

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
    inputs: Arc<Mutex<HashMap<String, Inputs>>>,
}

impl Shared {
    /// `models` is the provider's API root, OpenRouter's
    /// [`crate::provider::openrouter::client::BASE`] for the real one.
    pub fn new(data: DataDir, models: impl Into<String>) -> Self {
        Self {
            chats: Arc::new(Chats::new(data.clone())),
            index: Arc::default(),
            replies: Arc::default(),
            data,
            models: models.into(),
            sites: Arc::default(),
            inputs: Arc::default(),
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
        let (key, _) = self.openrouter_key()?.ok_or_else(|| ProviderError::NoKey {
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

    /// The settings as the file holds them.
    pub(crate) fn settings(&self) -> Result<Settings, Error> {
        Ok(Settings::read(&self.data)?)
    }

    /// Reads the settings, empty ones when the folder has none yet, hands
    /// them to `change`, and writes them back when
    /// it reports what to answer with. The file is written once, with every
    /// key it held in its place, so a change to one key cannot drop another.
    pub(crate) fn change_settings<T>(
        &self,
        change: impl FnOnce(&mut Settings) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let mut settings = Settings::read_or_new(&self.data)?;
        let answer = change(&mut settings)?;
        settings.save(&self.data)?;
        Ok(answer)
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
        Ok(picked(service, secrets.active(service.name())))
    }

    /// The OpenRouter key in use and where it came from.
    pub(crate) fn openrouter_key(&self) -> Result<Option<(Key, Source)>, Error> {
        self.key(Service::OpenRouter)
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
