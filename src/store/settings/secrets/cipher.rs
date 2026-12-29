use std::fmt;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use serde_json::ser::{PrettyFormatter, Serializer};
use zeroize::{Zeroize, Zeroizing};

/// Environment variable holding a 32-byte master key encoded as base64 or hex.
pub const KEY_ENV: &str = "TAVERNE_SECRETS_KEY";

/// Environment variable naming a file outside the data folder that holds the
/// 32-byte master key (raw 32 bytes, or trimmed base64 or hex text).
pub const KEY_FILE_ENV: &str = "TAVERNE_SECRETS_KEY_FILE";

const ENVELOPE_MARKER: &str = "$taverne_encrypted";
const ENVELOPE_VERSION: u64 = 1;
const ALGORITHM: &str = "xchacha20poly1305";
const AAD: &[u8] = b"taverne-secrets-v1:xchacha20poly1305";
const KEY_LEN: usize = 32;
const NONCE_LEN: usize = 24;
const MAX_KEY_FILE_BYTES: u64 = 1024;
const REDACTED: &str = "<redacted>";
const INDENT: &[u8] = b"    ";

/// Why the master key for `secrets.json` encryption could not be loaded.
#[derive(Debug, thiserror::Error)]
pub enum SecretsKeyError {
    #[error("both {KEY_ENV} and {KEY_FILE_ENV} are set; set only one")]
    BothSet,
    #[error("{KEY_ENV} is not a valid 32-byte base64 or 64-character hex key")]
    InvalidEnv,
    #[error("{KEY_FILE_ENV} at {}: {source}", path.display())]
    ReadFile { path: PathBuf, source: io::Error },
    #[error(
        "{KEY_FILE_ENV} at {} is not a valid 32-byte key (raw, base64, or hex)",
        path.display()
    )]
    InvalidFile { path: PathBuf },
}

/// Why `secrets.json` could not be encrypted or decrypted.
#[derive(Debug, thiserror::Error)]
pub enum SecretsCipherError {
    #[error("secrets.json is encrypted; set {KEY_ENV} or {KEY_FILE_ENV}")]
    KeyRequired,
    #[error("secrets.json uses an unsupported encryption envelope")]
    UnsupportedEnvelope,
    #[error("secrets.json has a malformed encryption envelope")]
    MalformedEnvelope,
    #[error("failed to decrypt secrets.json: wrong key or corrupted data")]
    DecryptionFailed,
    #[error("failed to encrypt secrets.json")]
    EncryptionFailed,
}

struct KeyBytes([u8; KEY_LEN]);

impl Drop for KeyBytes {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

/// Master key for envelope-encrypting `secrets.json` at rest with
/// XChaCha20-Poly1305. `Debug` and `Display` print `<redacted>`, and the raw
/// key bytes are zeroized when the last handle drops.
#[derive(Clone)]
pub struct SecretsCipher {
    key: Arc<KeyBytes>,
}

impl fmt::Debug for SecretsCipher {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "SecretsCipher({REDACTED})")
    }
}

impl fmt::Display for SecretsCipher {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(REDACTED)
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    #[serde(rename = "$taverne_encrypted")]
    version: u64,
    alg: String,
    nonce: String,
    ciphertext: String,
}

impl SecretsCipher {
    /// Builds a cipher from a raw 32-byte master key.
    pub fn from_bytes(key: [u8; KEY_LEN]) -> Self {
        Self {
            key: Arc::new(KeyBytes(key)),
        }
    }

    /// Parses a master key encoded as 64-character hex or base64 (standard or
    /// URL-safe, with or without padding), ignoring surrounding whitespace.
    pub fn from_key_str(text: &str) -> Result<Self, SecretsKeyError> {
        let key = decode_key_str(text).ok_or(SecretsKeyError::InvalidEnv)?;
        Ok(Self { key: Arc::new(key) })
    }

    /// Reads a master key from `path`: either 32 raw bytes or trimmed base64
    /// or hex text.
    pub fn from_key_file(path: &Path) -> Result<Self, SecretsKeyError> {
        let file = File::open(path).map_err(|source| SecretsKeyError::ReadFile {
            path: path.to_path_buf(),
            source,
        })?;
        let mut raw = Zeroizing::new(Vec::new());
        file.take(MAX_KEY_FILE_BYTES + 1)
            .read_to_end(&mut raw)
            .map_err(|source| SecretsKeyError::ReadFile {
                path: path.to_path_buf(),
                source,
            })?;
        if raw.len() as u64 > MAX_KEY_FILE_BYTES {
            return Err(SecretsKeyError::InvalidFile {
                path: path.to_path_buf(),
            });
        }
        if let Ok(bytes) = <[u8; KEY_LEN]>::try_from(raw.as_slice()) {
            return Ok(Self::from_bytes(bytes));
        }
        let text = str::from_utf8(&raw).map_err(|_| SecretsKeyError::InvalidFile {
            path: path.to_path_buf(),
        })?;
        let key = decode_key_str(text).ok_or_else(|| SecretsKeyError::InvalidFile {
            path: path.to_path_buf(),
        })?;
        Ok(Self { key: Arc::new(key) })
    }

    /// Loads the master key from `TAVERNE_SECRETS_KEY` or
    /// `TAVERNE_SECRETS_KEY_FILE`. Returns `Ok(None)` when neither variable is
    /// set (plaintext mode), and fails when both are set or the value is
    /// invalid.
    pub fn from_env() -> Result<Option<Self>, SecretsKeyError> {
        let direct = std::env::var_os(KEY_ENV).filter(|value| !value.is_empty());
        let file = std::env::var_os(KEY_FILE_ENV).filter(|value| !value.is_empty());
        match (direct, file) {
            (Some(_), Some(_)) => Err(SecretsKeyError::BothSet),
            (Some(raw), None) => {
                let text = raw.into_string().map_err(|_| SecretsKeyError::InvalidEnv)?;
                let text = Zeroizing::new(text);
                Self::from_key_str(&text).map(Some)
            }
            (None, Some(path)) => Self::from_key_file(Path::new(&path)).map(Some),
            (None, None) => Ok(None),
        }
    }

    /// Whether a parsed JSON value is a taverne encryption envelope rather
    /// than a plaintext SillyTavern `secrets.json`.
    pub(crate) fn is_envelope(value: &Value) -> bool {
        value
            .as_object()
            .is_some_and(|object| object.contains_key(ENVELOPE_MARKER))
    }

    /// Encrypts `plaintext` with a fresh random 192-bit nonce and renders the
    /// self-describing JSON envelope.
    pub(crate) fn encrypt(&self, plaintext: &[u8]) -> Result<String, SecretsCipherError> {
        let mut nonce = [0u8; NONCE_LEN];
        getrandom::getrandom(&mut nonce).map_err(|_| SecretsCipherError::EncryptionFailed)?;
        let cipher = XChaCha20Poly1305::new((&self.key.0).into());
        let ciphertext = cipher
            .encrypt(
                &XNonce::from(nonce),
                Payload {
                    msg: plaintext,
                    aad: AAD,
                },
            )
            .map_err(|_| SecretsCipherError::EncryptionFailed)?;
        let envelope = Envelope {
            version: ENVELOPE_VERSION,
            alg: ALGORITHM.to_owned(),
            nonce: STANDARD.encode(nonce),
            ciphertext: STANDARD.encode(ciphertext),
        };
        let mut rendered = Vec::new();
        let mut writer =
            Serializer::with_formatter(&mut rendered, PrettyFormatter::with_indent(INDENT));
        envelope
            .serialize(&mut writer)
            .map_err(|_| SecretsCipherError::EncryptionFailed)?;
        String::from_utf8(rendered).map_err(|_| SecretsCipherError::EncryptionFailed)
    }

    /// Validates and decrypts an encryption envelope, returning the plaintext
    /// JSON in a zeroizing buffer.
    pub(crate) fn decrypt(&self, value: &Value) -> Result<Zeroizing<String>, SecretsCipherError> {
        let (nonce, ciphertext) = parse_envelope(value)?;
        let cipher = XChaCha20Poly1305::new((&self.key.0).into());
        let raw = cipher
            .decrypt(
                &XNonce::from(nonce),
                Payload {
                    msg: &ciphertext,
                    aad: AAD,
                },
            )
            .map_err(|_| SecretsCipherError::DecryptionFailed)?;
        match String::from_utf8(raw) {
            Ok(text) => Ok(Zeroizing::new(text)),
            Err(invalid) => {
                let mut bytes = invalid.into_bytes();
                bytes.zeroize();
                Err(SecretsCipherError::DecryptionFailed)
            }
        }
    }
}

fn parse_envelope(value: &Value) -> Result<([u8; NONCE_LEN], Vec<u8>), SecretsCipherError> {
    let Some(object) = value.as_object() else {
        return Err(SecretsCipherError::MalformedEnvelope);
    };
    if object.get(ENVELOPE_MARKER).and_then(Value::as_u64) != Some(ENVELOPE_VERSION) {
        return Err(SecretsCipherError::UnsupportedEnvelope);
    }
    if let Some(alg) = object.get("alg")
        && alg.as_str() != Some(ALGORITHM)
    {
        return Err(SecretsCipherError::UnsupportedEnvelope);
    }
    let envelope: Envelope =
        serde_json::from_value(value.clone()).map_err(|_| SecretsCipherError::MalformedEnvelope)?;
    let nonce_bytes = STANDARD
        .decode(&envelope.nonce)
        .map_err(|_| SecretsCipherError::MalformedEnvelope)?;
    let nonce: [u8; NONCE_LEN] = nonce_bytes
        .try_into()
        .map_err(|_| SecretsCipherError::MalformedEnvelope)?;
    let ciphertext = STANDARD
        .decode(&envelope.ciphertext)
        .map_err(|_| SecretsCipherError::MalformedEnvelope)?;
    Ok((nonce, ciphertext))
}

fn decode_key_str(text: &str) -> Option<KeyBytes> {
    let trimmed = text.trim();
    if trimmed.len() == KEY_LEN * 2 && trimmed.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return decode_hex(trimmed);
    }
    for engine in [&STANDARD, &STANDARD_NO_PAD, &URL_SAFE, &URL_SAFE_NO_PAD] {
        if let Ok(decoded) = engine.decode(trimmed) {
            let decoded = Zeroizing::new(decoded);
            if let Ok(bytes) = <[u8; KEY_LEN]>::try_from(decoded.as_slice()) {
                return Some(KeyBytes(bytes));
            }
        }
    }
    None
}

fn decode_hex(hex: &str) -> Option<KeyBytes> {
    let bytes = hex.as_bytes();
    if bytes.len() != KEY_LEN * 2 {
        return None;
    }
    let mut out = KeyBytes([0u8; KEY_LEN]);
    let (pairs, _) = bytes.as_chunks::<2>();
    for (slot, &[hi, lo]) in out.0.iter_mut().zip(pairs) {
        let high = hex_nibble(hi)?;
        let low = hex_nibble(lo)?;
        *slot = (high << 4) | low;
    }
    Some(out)
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}
