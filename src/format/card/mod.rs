mod archive;
/// BYAF, Backyard AI's archive of a character and its scenarios.
pub mod byaf;
/// CharX, the ZIP archive of a V3 card and its assets.
pub mod charx;
mod fields;
mod json;
mod png;

pub use archive::{LARGEST_ARCHIVE, LARGEST_ENTRY};
pub use fields::{Card, DepthPrompt, Extensions, validate_patch};
pub use json::{from_json, to_json};
pub use png::{read, write};

/// Why a card, or the file meant to carry one, cannot be read.
#[derive(Debug, thiserror::Error)]
pub enum CardError {
    #[error("not a PNG file")]
    NotPng,
    #[error("the PNG ends inside a chunk")]
    Truncated,
    #[error("a PNG chunk fails its checksum")]
    Checksum,
    #[error("the PNG holds no character card")]
    NoCard,
    #[error("the card is not base64: {0}")]
    Base64(#[from] base64::DecodeError),
    #[error("the card is not JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("the archive cannot be read: {0}")]
    Archive(String),
    #[error("{0:?} would unpack outside the archive's folder")]
    Outside(String),
    #[error("the archive unpacks past {0} bytes")]
    TooLarge(u64),
    #[error("the archive holds no {0}")]
    Lacks(&'static str),
    #[error("the card is not one taverne can read: {0}")]
    Invalid(&'static str),
}

/// `text` as JavaScript's `encodeURI` writes it, which is how SillyTavern
/// names the file in its export's `Content-Disposition`
/// (<https://tc39.es/ecma262/#sec-encodeuri-uri>). A quote or a byte outside
/// ASCII is escaped, so the header stays one valid quoted string.
pub fn encode_uri(text: &str) -> String {
    const KEPT: &[u8] = b"-_.!~*'();/?:@&=+$,#";
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || KEPT.contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}
