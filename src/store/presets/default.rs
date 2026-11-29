use serde_json::{Map, Value};

use crate::store::data_dir::{DataDir, Kind};
use crate::store::presets::folder::{Folder, PresetError};
use crate::store::settings::file::{Settings, SettingsError};

/// The name SillyTavern gives the chat completion preset it ships.
pub const NAME: &str = "Default";

/// SillyTavern 1.19.0's `default/content/presets/openai/Default.json`
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/default/content/presets/openai/Default.json>),
/// which SillyTavern copies into a new user's folder on its first run.
const SHIPPED: &str = include_str!("Default.json");

/// Why the first run could not set the data folder up.
#[derive(Debug, thiserror::Error)]
pub enum SeedError {
    #[error(transparent)]
    Preset(#[from] PresetError),
    #[error(transparent)]
    Settings(#[from] SettingsError),
}

/// Sets up a data folder that has no `settings.json`, as on the first run, so
/// that a reply works without a preset being made first: writes SillyTavern's
/// shipped chat completion preset unless one of its name is there, and writes
/// a `settings.json` that selects it. A folder that has a `settings.json` is
/// left as it is. Answers whether it set the folder up.
pub fn seed(data: &DataDir) -> Result<bool, SeedError> {
    if data.settings().exists() {
        return Ok(false);
    }
    let presets = Folder::new(data, Kind::OpenAiSettings);
    if !presets.names()?.iter().any(|name| name == NAME) {
        let fields: Map<String, Value> =
            serde_json::from_str(SHIPPED).expect("the shipped preset is a JSON object");
        presets.save(NAME, &fields)?;
    }
    Settings::change::<_, SeedError>(data, |settings| {
        settings.set_preset(NAME);
        Ok(())
    })?;
    Ok(true)
}
