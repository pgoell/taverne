use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::provider::chat::openrouter::client::REFERER;
use crate::provider::http;
use crate::provider::key::Key;

/// OpenRouter's OAuth PKCE authorization page.
/// <https://openrouter.ai/docs/guides/overview/auth/oauth>
pub const AUTH_URL: &str = "https://openrouter.ai/auth";

/// Default label stored in SillyTavern's `secrets.json` for a key minted
/// through OpenRouter OAuth.
pub const DEFAULT_LABEL: &str = "OpenRouter OAuth";

const CHALLENGE_METHOD: &str = "S256";
const DEFAULT_TTL: Duration = Duration::from_secs(600);
const MAX_PENDING: usize = 32;

/// Why exchanging an OpenRouter authorization code failed.
#[derive(Debug, thiserror::Error)]
pub enum OAuthError {
    #[error("OpenRouter rejected the authorization code (status {status}): {message}")]
    Rejected { status: u16, message: String },
    #[error("could not reach OpenRouter to finish connecting: {0}")]
    Transport(#[from] reqwest::Error),
    #[error(transparent)]
    Blocked(#[from] http::Blocked),
    #[error("OpenRouter returned no API key")]
    EmptyKey,
}

#[derive(Debug)]
struct Entry {
    verifier: Key,
    label: String,
    expires_at: Instant,
}

/// Short-lived, single-use OpenRouter PKCE sessions kept in memory on the
/// server so `code_verifier` never reaches the browser.
#[derive(Debug)]
pub struct Pending {
    entries: Mutex<HashMap<String, Entry>>,
    ttl: Duration,
}

impl Default for Pending {
    fn default() -> Self {
        Self::new(DEFAULT_TTL)
    }
}

impl Pending {
    /// Creates a store whose pending sessions expire after `ttl`.
    pub fn new(ttl: Duration) -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            ttl,
        }
    }

    /// Starts a new PKCE session, stores its `code_verifier` under a random
    /// `state` token, and returns the OpenRouter authorization URL.
    pub fn begin(&self, callback_url: &str, label: impl Into<String>) -> String {
        let state = random_token();
        let verifier = random_token();
        let challenge = challenge_of(&verifier);
        let now = Instant::now();
        let entry = Entry {
            verifier: Key::new(verifier),
            label: label.into(),
            expires_at: now + self.ttl,
        };
        let mut entries = self
            .entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        prune(&mut entries, now);
        if entries.len() >= MAX_PENDING
            && let Some(oldest) = oldest_key(&entries)
        {
            entries.remove(&oldest);
        }
        entries.insert(state.clone(), entry);
        build_authorize_url(callback_url, &challenge, &state)
    }

    /// Consumes the pending session for `state`, returning its `code_verifier`
    /// and label if it exists and has not expired.
    pub fn take(&self, state: &str) -> Option<(Key, String)> {
        let now = Instant::now();
        let mut entries = self
            .entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        prune(&mut entries, now);
        let entry = entries.remove(state)?;
        (entry.expires_at > now).then_some((entry.verifier, entry.label))
    }
}

/// Computes the RFC 7636 `S256` `code_challenge` for `verifier`.
/// <https://datatracker.ietf.org/doc/html/rfc7636#section-4.2>
pub fn challenge_of(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

#[derive(Serialize)]
struct ExchangeRequest<'a> {
    code: &'a str,
    code_verifier: &'a str,
    code_challenge_method: &'static str,
}

#[derive(Deserialize)]
struct ExchangeResponse {
    key: Option<String>,
}

/// Exchanges an OpenRouter OAuth authorization `code` and its server-held
/// `verifier` at `{base}/auth/keys` for a user API key using
/// [`http::Policy::from_env`].
/// <https://openrouter.ai/docs/guides/overview/auth/oauth>
pub async fn exchange(base: &str, code: &str, verifier: &Key) -> Result<Key, OAuthError> {
    exchange_with_policy(base, code, verifier, http::Policy::from_env()).await
}

/// Exchanges an OpenRouter OAuth authorization `code` and `verifier` while
/// enforcing outbound HTTP `policy`.
pub async fn exchange_with_policy(
    base: &str,
    code: &str,
    verifier: &Key,
    policy: http::Policy,
) -> Result<Key, OAuthError> {
    let http = http::Client::with_policy(policy);
    let url = format!("{}/auth/keys", base.trim_end_matches('/'));
    let response = http
        .post(&url)?
        .header("HTTP-Referer", REFERER)
        .header("X-Title", crate::NAME)
        .json(&ExchangeRequest {
            code,
            code_verifier: verifier.secret(),
            code_challenge_method: CHALLENGE_METHOD,
        })
        .send()
        .await?;
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(OAuthError::Rejected {
            status: status.as_u16(),
            message: upstream_message(&body, code, verifier),
        });
    }
    let parsed: ExchangeResponse = serde_json::from_str(&body).map_err(|_| OAuthError::EmptyKey)?;
    let raw = parsed.key.as_deref().map(str::trim).unwrap_or_default();
    if raw.is_empty() {
        return Err(OAuthError::EmptyKey);
    }
    Ok(Key::new(raw))
}

fn upstream_message(body: &str, code: &str, verifier: &Key) -> String {
    let parsed: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let raw = parsed["error"]["message"]
        .as_str()
        .or_else(|| parsed["message"].as_str())
        .unwrap_or(body)
        .trim();
    let scrubbed = verifier.redact(raw);
    let scrubbed = if code.is_empty() {
        scrubbed
    } else {
        scrubbed.replace(code, "<redacted>")
    };
    if scrubbed.is_empty() {
        "try connecting again".to_owned()
    } else {
        scrubbed
    }
}

fn prune(entries: &mut HashMap<String, Entry>, now: Instant) {
    entries.retain(|_, entry| entry.expires_at > now);
}

fn oldest_key(entries: &HashMap<String, Entry>) -> Option<String> {
    entries
        .iter()
        .min_by_key(|(_, entry)| entry.expires_at)
        .map(|(state, _)| state.clone())
}

fn random_token() -> String {
    let mut bytes = [0u8; 32];
    getrandom::getrandom(&mut bytes).expect("the system has a random source");
    URL_SAFE_NO_PAD.encode(bytes)
}

fn build_authorize_url(callback_url: &str, challenge: &str, state: &str) -> String {
    format!(
        "{AUTH_URL}?callback_url={}&code_challenge={challenge}&code_challenge_method={CHALLENGE_METHOD}&state={state}",
        percent_encode(callback_url)
    )
}

/// RFC 3986 percent-encoding for a query parameter value.
/// <https://datatracker.ietf.org/doc/html/rfc3986#section-2.3>
fn percent_encode(input: &str) -> String {
    let mut encoded = String::with_capacity(input.len());
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(char::from(byte));
        } else {
            encoded.push('%');
            encoded.push(hex_digit(byte >> 4));
            encoded.push(hex_digit(byte & 0x0f));
        }
    }
    encoded
}

fn hex_digit(nibble: u8) -> char {
    match nibble {
        0..=9 => char::from(b'0' + nibble),
        _ => char::from(b'A' + (nibble - 10)),
    }
}
