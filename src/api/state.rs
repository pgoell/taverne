use crate::api::error::Error;
use crate::store::data_dir::DataDir;
use crate::store::settings::file::Settings;

/// What every route works on: the data folder it reads and writes, and the API
/// root the model list comes from, which a test points at a server of its own.
#[derive(Clone, Debug)]
pub struct Shared {
    data: DataDir,
    models: String,
}

impl Shared {
    /// `models` is the provider's API root, OpenRouter's
    /// [`crate::provider::openrouter::client::BASE`] for the real one.
    pub fn new(data: DataDir, models: impl Into<String>) -> Self {
        Self {
            data,
            models: models.into(),
        }
    }

    pub fn data(&self) -> &DataDir {
        &self.data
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
}
