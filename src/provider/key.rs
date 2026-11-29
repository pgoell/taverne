use std::fmt;

use crate::provider::error::ProviderError;

const REDACTED: &str = "<redacted>";

/// An API key. `Debug` and `Display` show the marker instead of the secret, so
/// a key cannot reach a log line, a panic message or an error.
#[derive(Clone, PartialEq, Eq)]
pub struct Key(String);

impl Key {
    /// Takes a key the caller already holds.
    pub fn new(secret: impl Into<String>) -> Self {
        Self(secret.into())
    }

    /// Reads the key from the environment variable `var`, the only place a key
    /// comes from: never the data folder and never the repository. A variable
    /// that is unset, empty or not text counts as missing.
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
