use std::fmt;

use crate::provider::error::ProviderError;

const REDACTED: &str = "<redacted>";

/// SillyTavern's `getMaskedValue` in `src/endpoints/secrets.js`: a key of up
/// to ten characters shows as ten stars, a longer one as seven stars and its
/// last three characters.
const MASK_LENGTH: usize = 10;
const MASK_SHOWN: usize = 3;

/// Where the key in use came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The environment variable, which overrides the stored key.
    Environment,
    /// The `secrets.json` of the data folder.
    Stored,
}

/// An API key. `Debug` and `Display` show the marker instead of the secret, so
/// a key cannot reach a log line, a panic message or an error.
#[derive(Clone, PartialEq, Eq)]
pub struct Key(String);

impl Key {
    /// Takes a key the caller already holds.
    pub fn new(secret: impl Into<String>) -> Self {
        Self(secret.into())
    }

    /// Reads the key from the environment variable `var`. A variable that is
    /// unset, empty or not text counts as missing.
    pub fn from_env(var: &str) -> Result<Self, ProviderError> {
        let secret = std::env::var(var).unwrap_or_default();
        let secret = secret.trim();
        if secret.is_empty() {
            return Err(ProviderError::NoKey {
                var: var.to_owned(),
            });
        }
        Ok(Self(secret.to_owned()))
    }

    /// The key of the environment variable `var` when it holds one, else
    /// `stored`, the key the data folder keeps, with where it came from. `None`
    /// when neither holds a key.
    pub fn pick(var: &str, stored: Option<&str>) -> Option<(Self, Source)> {
        Self::pick_from(Self::from_env(var).ok(), stored)
    }

    pub(crate) fn pick_from(
        environment: Option<Self>,
        stored: Option<&str>,
    ) -> Option<(Self, Source)> {
        if let Some(key) = environment {
            return Some((key, Source::Environment));
        }
        let stored = stored?.trim();
        (!stored.is_empty()).then(|| (Self(stored.to_owned()), Source::Stored))
    }

    /// The key masked as SillyTavern shows it, which tells two keys apart
    /// without giving either away.
    ///
    /// ```
    /// use taverne::provider::key::Key;
    ///
    /// assert_eq!(Key::new("sk-or-v1-0123456789abc").hint(), "*******abc");
    /// assert_eq!(Key::new("short").hint(), "**********");
    /// ```
    pub fn hint(&self) -> String {
        let length = self.0.chars().count();
        if length <= MASK_LENGTH {
            return "*".repeat(MASK_LENGTH);
        }
        let end: String = self.0.chars().skip(length - MASK_SHOWN).collect();
        format!("{}{end}", "*".repeat(MASK_LENGTH - MASK_SHOWN))
    }

    /// Whether there is no key at all, as for a local server that wants none.
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The key itself, for a service that wants it somewhere other than a
    /// `Bearer` header, such as a header of its own, DeepL's own scheme or a
    /// field of a request body. Crate-private, so no answer can carry it.
    pub(crate) fn secret(&self) -> &str {
        &self.0
    }

    /// The `Authorization` header's value.
    pub(crate) fn bearer(&self) -> String {
        format!("Bearer {}", self.0)
    }

    /// Replaces the secret in text that came from outside, which may quote the
    /// request it answers.
    pub(crate) fn redact(&self, text: &str) -> String {
        if self.0.is_empty() {
            return text.to_owned();
        }
        text.replace(&self.0, REDACTED)
    }
}

impl fmt::Debug for Key {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "Key({REDACTED})")
    }
}

impl fmt::Display for Key {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(REDACTED)
    }
}
