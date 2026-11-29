use std::sync::{Arc, Mutex, PoisonError};

use crate::api::error::Error;
use crate::provider::key::{Key, Source};
use crate::provider::openrouter::client::KEY_VAR;
use crate::store::characters::sites::Sites;
use crate::store::chats::Chats;
use crate::store::data_dir::DataDir;
use crate::store::index::Index;
use crate::store::settings::file::Settings;
use crate::store::settings::secrets::{OPENROUTER, Secrets};

/// What every route works on: the data folder it reads and writes, and the API
/// root the model list comes from, which a test points at a server of its own.
#[derive(Clone, Debug)]
pub struct Shared {
    data: DataDir,
    chats: Arc<Chats>,
    index: Arc<Mutex<Option<Arc<Index>>>>,
    models: String,
    sites: Arc<Sites>,
}

impl Shared {
    /// `models` is the provider's API root, OpenRouter's
    /// [`crate::provider::openrouter::client::BASE`] for the real one.
    pub fn new(data: DataDir, models: impl Into<String>) -> Self {
        Self {
            chats: Arc::new(Chats::new(data.clone())),
            index: Arc::default(),
            data,
            models: models.into(),
            sites: Arc::default(),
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

    /// The settings as the file holds them.
    pub(crate) fn settings(&self) -> Result<Settings, Error> {
        Ok(Settings::read(&self.data)?)
    }

    /// Reads the settings, hands them to `change`, and writes them back when
    /// it reports what to answer with. The file is written once, with every
    /// key it held in its place, so a change to one key cannot drop another.
    pub(crate) fn change_settings<T>(
        &self,
        change: impl FnOnce(&mut Settings) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let mut settings = self.settings()?;
        let answer = change(&mut settings)?;
        settings.save(&self.data)?;
        Ok(answer)
    }

    /// The keys of the data folder's `secrets.json`.
    pub(crate) fn secrets(&self) -> Result<Secrets, Error> {
        Ok(Secrets::read(&self.data)?)
    }

    /// The OpenRouter key in use and where it came from: the
    /// [`KEY_VAR`] environment variable when it holds one, else the active
    /// key of `secrets.json`.
    pub(crate) fn openrouter_key(&self) -> Result<Option<(Key, Source)>, Error> {
        let secrets = self.secrets()?;
        Ok(Key::pick(KEY_VAR, secrets.active(OPENROUTER)))
    }
}
