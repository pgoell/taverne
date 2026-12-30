/// Envelope encryption at rest for `secrets.json`.
pub mod cipher;

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use serde_json::{Value, json};
use zeroize::Zeroizing;

pub use cipher::{KEY_ENV, KEY_FILE_ENV, SecretsCipher, SecretsCipherError, SecretsKeyError};

use crate::provider::key::Key;
use crate::store::data_dir::DataDir;
use crate::store::settings::file::{Settings, SettingsError};

/// The name SillyTavern keeps the OpenRouter key under, `SECRET_KEYS.OPENROUTER`.
pub const OPENROUTER: &str = "api_key_openrouter";

/// A provider `secrets.json` keeps keys for, by the name SillyTavern's
/// `SECRET_KEYS` in `src/endpoints/secrets.js` gives it. SubQ is taverne's
/// own: SillyTavern has no such source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    OpenRouter,
    OpenAi,
    Claude,
    /// Google AI Studio.
    MakerSuite,
    MistralAi,
    Cohere,
    Perplexity,
    Groq,
    DeepSeek,
    XAi,
    SubQ,
    /// A chat completion server of the user's own choosing.
    Custom,
    Vllm,
    NovelAi,
    Horde,
}

impl Service {
    pub const ALL: [Self; 15] = [
        Self::OpenRouter,
        Self::OpenAi,
        Self::Claude,
        Self::MakerSuite,
        Self::MistralAi,
        Self::Cohere,
        Self::Perplexity,
        Self::Groq,
        Self::DeepSeek,
        Self::XAi,
        Self::SubQ,
        Self::Custom,
        Self::Vllm,
        Self::NovelAi,
        Self::Horde,
    ];

    /// The name SillyTavern's settings call the provider by, which is the
    /// `chat_completion_source` of a chat completion provider.
    pub fn slug(self) -> &'static str {
        match self {
            Self::OpenRouter => "openrouter",
            Self::OpenAi => "openai",
            Self::Claude => "claude",
            Self::MakerSuite => "makersuite",
            Self::MistralAi => "mistralai",
            Self::Cohere => "cohere",
            Self::Perplexity => "perplexity",
            Self::Groq => "groq",
            Self::DeepSeek => "deepseek",
            Self::XAi => "xai",
            Self::SubQ => "subq",
            Self::Custom => "custom",
            Self::Vllm => "vllm",
            Self::NovelAi => "novel",
            Self::Horde => "horde",
        }
    }

    /// The provider SillyTavern calls `slug`, if `secrets.json` keeps keys
    /// for it.
    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|service| service.slug() == slug)
    }

    /// The name the provider's keys sit under in `secrets.json`,
    /// `api_key_` and its slug.
    pub fn name(self) -> String {
        format!("api_key_{}", self.slug())
    }

    /// The environment variable whose key overrides the stored one, for the
    /// providers taverne reads one for.
    pub fn var(self) -> Option<&'static str> {
        match self {
            Self::OpenRouter => Some("OPENROUTER_API_KEY"),
            Self::OpenAi => Some("OPENAI_API_KEY"),
            _ => None,
        }
    }
}

fn lock(path: &Path) -> Arc<Mutex<()>> {
    static LOCKS: LazyLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> = LazyLock::new(Mutex::default);
    let mut locks = LOCKS.lock().unwrap_or_else(PoisonError::into_inner);
    Arc::clone(locks.entry(path.to_owned()).or_default())
}

/// One key of a provider, as `secrets.json` lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub label: String,
    pub key: Key,
    pub active: bool,
}

/// SillyTavern's `secrets.json`, which keeps every provider key under a name
/// of its own. Since SillyTavern 1.13.2 a name holds a list of
/// `{id, value, label, active}` entries, one of them active; before that it
/// held the key as a plain string. Both read, and a write leaves every name it
/// does not touch as it was, the way `SecretManager` in
/// `src/endpoints/secrets.js` writes the file
/// (<https://github.com/SillyTavern/SillyTavern/blob/release/src/endpoints/secrets.js>).
///
/// ```
/// use taverne::store::settings::secrets::{OPENROUTER, Secrets};
///
/// let mut secrets = Secrets::parse(r#"{"api_key_openrouter": "sk-old"}"#).expect("parses");
/// assert_eq!(secrets.active(OPENROUTER), Some("sk-old"));
/// secrets.add(OPENROUTER, "sk-new", "taverne");
/// assert_eq!(secrets.active(OPENROUTER), Some("sk-new"));
/// secrets.remove_active(OPENROUTER);
/// assert_eq!(secrets.active(OPENROUTER), Some("sk-old"));
/// ```
#[derive(Clone)]
pub struct Secrets {
    file: Settings,
}

impl Secrets {
    /// Reads the text of a plaintext `secrets.json`. Fails with
    /// [`SecretsCipherError::KeyRequired`] if the text is an encrypted
    /// envelope.
    pub fn parse(text: &str) -> Result<Self, SettingsError> {
        Self::parse_with(text, None)
    }

    /// Reads the `secrets.json` of the data folder, decrypting it when wrapped
    /// in an encrypted envelope and `data` carries a [`SecretsCipher`]. A
    /// folder with no `secrets.json` yet has no keys.
    pub fn read(data: &DataDir) -> Result<Self, SettingsError> {
        let path = data.secrets();
        match fs::read_to_string(&path) {
            Ok(text) => {
                let text = Zeroizing::new(text);
                Self::parse_with(&text, data.secrets_cipher())
            }
            Err(source) if source.kind() == io::ErrorKind::NotFound => Self::parse("{}"),
            Err(source) => Err(SettingsError::Io { path, source }),
        }
    }

    /// Writes the keys over the `secrets.json` of the data folder, as
    /// SillyTavern writes it, or wrapped in an encrypted envelope when `data`
    /// carries a [`SecretsCipher`].
    pub fn save(&self, data: &DataDir) -> Result<(), SettingsError> {
        let rendered = Zeroizing::new(self.file.render());
        match data.secrets_cipher() {
            Some(cipher) => {
                let envelope = cipher.encrypt(rendered.as_bytes())?;
                data.write_private(&data.secrets(), &mut envelope.as_bytes())?;
            }
            None => {
                data.write_private(&data.secrets(), &mut rendered.as_bytes())?;
            }
        }
        Ok(())
    }

    /// Reads the `secrets.json` of the data folder, hands it to `change`, and
    /// writes it back when `change` left it different. One change at a time
    /// runs on each data folder, so two that overlap cannot lose either's
    /// keys; a write made by SillyTavern in between still can.
    ///
    /// A change that touches the settings too calls [`Settings::change`] from
    /// inside `change`, never the other way round, so that two such changes
    /// cannot wait for each other.
    pub fn change<T, E: From<SettingsError>>(
        data: &DataDir,
        change: impl FnOnce(&mut Self) -> Result<T, E>,
    ) -> Result<T, E> {
        let lock = lock(&data.secrets());
        let _held = lock.lock().unwrap_or_else(PoisonError::into_inner);
        let mut secrets = Self::read(data)?;
        let before = Zeroizing::new(secrets.file.render());
        let answer = change(&mut secrets)?;
        if *Zeroizing::new(secrets.file.render()) != *before {
            secrets.save(data)?;
        }
        Ok(answer)
    }

    fn parse_with(text: &str, cipher: Option<&SecretsCipher>) -> Result<Self, SettingsError> {
        let value: Value = serde_json::from_str(text)?;
        if SecretsCipher::is_envelope(&value) {
            let cipher = cipher.ok_or(SecretsCipherError::KeyRequired)?;
            let plaintext = cipher.decrypt(&value)?;
            let parsed =
                Settings::parse(&plaintext).map_err(|_| SecretsCipherError::DecryptionFailed)?;
            return Ok(Self { file: parsed });
        }
        Ok(Self {
            file: Settings::from_value(value)?,
        })
    }

    /// The key in use under `name`: the active entry, or the plain string an
    /// older SillyTavern wrote. `None` when there is none or it is empty.
    pub fn active(&self, name: &str) -> Option<&str> {
        let value = match self.file.at(&[name])? {
            Value::String(value) => value.as_str(),
            Value::Array(entries) => entries
                .iter()
                .find(|entry| entry["active"] == true)?
                .get("value")?
                .as_str()?,
            _ => return None,
        };
        (!value.is_empty()).then_some(value)
    }

    /// Adds `value` under `name` as the active entry, and makes every entry
    /// that was there inactive, as SillyTavern's `writeSecret` does. A plain
    /// string an older SillyTavern wrote becomes the first entry, as its
    /// migration turns it.
    pub fn add(&mut self, name: &str, value: &str, label: &str) {
        let mut entries = self.entries(name);
        for entry in &mut entries {
            entry["active"] = Value::Bool(false);
        }
        entries.push(json!({
            "id": id(),
            "value": value,
            "label": label,
            "active": true,
        }));
        self.file.set(&[name], Value::Array(entries));
    }

    /// Takes the active entry under `name` out, as SillyTavern's
    /// `deleteSecret` with no id does: the first entry left becomes active, and
    /// the name goes when no entry is left. Answers whether there was one.
    pub fn remove_active(&mut self, name: &str) -> bool {
        let mut entries = self.entries(name);
        let Some(at) = entries.iter().position(|entry| entry["active"] == true) else {
            return false;
        };
        entries.remove(at);
        if entries.is_empty() {
            self.file.remove(&[name]);
            return true;
        }
        if !entries.iter().any(|entry| entry["active"] == true) {
            entries[0]["active"] = Value::Bool(true);
        }
        self.file.set(&[name], Value::Array(entries));
        true
    }

    /// Every key under `name`, in the order the file lists them. A plain
    /// string an older SillyTavern wrote is one active entry whose id is the
    /// name itself, so that it can be picked and removed like any other.
    pub fn list(&self, name: &str) -> Vec<Entry> {
        match self.file.at(&[name]) {
            Some(Value::Array(entries)) => entries
                .iter()
                .filter_map(|entry| {
                    Some(Entry {
                        id: entry["id"].as_str()?.to_owned(),
                        label: entry["label"].as_str().unwrap_or_default().to_owned(),
                        key: Key::new(entry["value"].as_str()?),
                        active: entry["active"] == true,
                    })
                })
                .collect(),
            Some(Value::String(value)) => vec![Entry {
                id: name.to_owned(),
                label: name.to_owned(),
                key: Key::new(value.as_str()),
                active: true,
            }],
            _ => Vec::new(),
        }
    }

    /// Makes the entry `id` under `name` the active one, as SillyTavern's
    /// `rotateSecret` does. Answers whether there was such an entry.
    pub fn select(&mut self, name: &str, id: &str) -> bool {
        let mut entries = self.entries_by_id(name);
        if !entries.iter().any(|entry| entry["id"] == id) {
            return false;
        }
        for entry in &mut entries {
            entry["active"] = Value::Bool(entry["id"] == id);
        }
        self.file.set(&[name], Value::Array(entries));
        true
    }

    /// Gives the entry `id` under `name` the label `label`, as SillyTavern's
    /// `renameSecret` does. Answers whether there was such an entry.
    pub fn rename(&mut self, name: &str, id: &str, label: &str) -> bool {
        let mut entries = self.entries_by_id(name);
        let Some(entry) = entries.iter_mut().find(|entry| entry["id"] == id) else {
            return false;
        };
        entry["label"] = Value::from(label);
        self.file.set(&[name], Value::Array(entries));
        true
    }

    /// Takes the entry `id` under `name` out, as SillyTavern's `deleteSecret`
    /// with an id does: when it was the active one, the first entry left
    /// becomes active. Answers whether there was such an entry.
    pub fn remove(&mut self, name: &str, id: &str) -> bool {
        let mut entries = self.entries_by_id(name);
        let Some(at) = entries.iter().position(|entry| entry["id"] == id) else {
            return false;
        };
        entries.remove(at);
        if entries.is_empty() {
            self.file.remove(&[name]);
            return true;
        }
        if !entries.iter().any(|entry| entry["active"] == true) {
            entries[0]["active"] = Value::Bool(true);
        }
        self.file.set(&[name], Value::Array(entries));
        true
    }

    /// The entries under `name`, with a plain string given the id
    /// [`Self::list`] shows for it.
    fn entries_by_id(&self, name: &str) -> Vec<Value> {
        let mut entries = self.entries(name);
        if let Some(Value::String(_)) = self.file.at(&[name]) {
            entries[0]["id"] = Value::from(name);
        }
        entries
    }

    fn entries(&self, name: &str) -> Vec<Value> {
        match self.file.at(&[name]) {
            Some(Value::Array(entries)) => entries.clone(),
            Some(Value::String(value)) => vec![json!({
                "id": id(),
                "value": value,
                "label": name,
                "active": true,
            })],
            _ => Vec::new(),
        }
    }
}

/// A random version 4 UUID, the kind of id SillyTavern gives an entry.
pub(crate) fn id() -> String {
    let mut bytes = [0u8; 16];
    getrandom::getrandom(&mut bytes).expect("the system has a random source");
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}
