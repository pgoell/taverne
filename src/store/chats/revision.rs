use std::fmt;

use sha2::{Digest, Sha256};

/// How many bytes of the digest a revision carries: enough that two versions
/// of one chat never share one by chance.
const KEPT: usize = 16;

/// Which version of a chat file a client last read. Every change names the
/// revision it was made against, and a file that has moved on since, by any
/// writer, SillyTavern and hand edits included, refuses it, so that two tabs
/// cannot overwrite each other.
///
/// It is a digest of the file's bytes rather than SillyTavern's
/// `chat_metadata.integrity`, which SillyTavern sets once per chat and keeps
/// across saves, so it cannot tell one save from the next.
#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct Revision(String);

impl Revision {
    /// The revision of a file that holds `bytes`.
    #[must_use]
    pub fn of(bytes: &[u8]) -> Self {
        Self::from_digest(&Sha256::digest(bytes))
    }

    /// The revision from an already computed SHA-256 digest.
    pub(crate) fn from_digest(digest: &[u8]) -> Self {
        Self(
            digest[..KEPT]
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect(),
        )
    }

    /// A revision as a client sent it back.
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Revision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
