use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use tiktoken_rs::{cl100k_base_singleton, o200k_base_singleton};

/// Matched as prefixes against the model name, so `gpt-4o-mini` and `o3-pro`
/// are covered without being listed.
const O200K_FAMILIES: [&str; 8] = [
    "gpt-4o",
    "chatgpt-4o",
    "gpt-4.1",
    "gpt-4.5",
    "gpt-5",
    "o1",
    "o3",
    "o4",
];

/// Checked after [`O200K_FAMILIES`], so `gpt-4o` does not fall to `gpt-4`.
const CL100K_FAMILIES: [&str; 2] = ["gpt-4", "gpt-3.5"];

/// SillyTavern's divisor of 3.35 from `public/scripts/tokenizers.js`.
const CHARS_PER_TOKEN_HUNDREDTHS: usize = 335;

/// A 10% margin, so a prompt built from an estimate does not overflow.
const WITH_MARGIN_HUNDREDTHS: usize = 110;

/// An estimate is summed in 670ths of a token, so SillyTavern's `110 / 335`
/// per byte and the whole and half tokens of [`units_of`] are all integers.
const UNITS_PER_TOKEN: usize = 2 * CHARS_PER_TOKEN_HUNDREDTHS;

const UNITS_PER_ESTIMATED_BYTE: usize = 2 * WITH_MARGIN_HUNDREDTHS;

/// The last code point of Latin Extended-B. Latin letters with accents up to
/// here keep SillyTavern's byte rate, which already overcounts them.
const LAST_LATIN: char = '\u{024F}';

/// Counted texts dropped at once, rather than evicting one by one, when the
/// cache grows past this.
const CACHE_LIMIT: usize = 65_536;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Encoding {
    O200kBase,
    Cl100kBase,
}

/// A counted text, keyed by its content rather than by a message id, so an
/// edit or a swipe misses the cache without anything having to invalidate it.
///
/// The text itself is not kept, so two texts of the same byte length whose
/// hashes collide would share one count. At the cache's size that is worth
/// far less than holding every message of every open chat in memory.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Counted {
    encoding: Encoding,
    hash: u64,
    bytes: usize,
}

/// Returns the encoding for a model id, or `None` when the model has no
/// tokenizer here and the caller must estimate.
///
/// The id is an OpenRouter one: an optional vendor, a `/`, then the model name.
/// Only a missing vendor or `openai` can carry a real tokenizer, so
/// `openai/gpt-4o` matches but a `gpt-4o` fine-tune served by another vendor
/// does not.
fn encoding_of(model: &str) -> Option<Encoding> {
    let id = model.to_ascii_lowercase();
    let (vendor, name) = match id.rsplit_once('/') {
        Some((vendor, name)) => (Some(vendor), name),
        None => (None, id.as_str()),
    };
    if !matches!(vendor, None | Some("openai")) {
        return None;
    }
    if O200K_FAMILIES.iter().any(|head| name.starts_with(head)) {
        return Some(Encoding::O200kBase);
    }
    if CL100K_FAMILIES.iter().any(|head| name.starts_with(head)) {
        return Some(Encoding::Cl100kBase);
    }
    None
}

/// Returns SillyTavern's estimate with its margin for ASCII and Latin text:
/// `bytes * 110 / 335`, rounded up.
///
/// Byte-level BPE tokenizers such as `cl100k_base` spend more than that on
/// other scripts: up to 1.34 tokens a character on everyday Chinese and Korean
/// and 2.2 on emoji, where SillyTavern's rate gives one token for a three byte
/// character. Every other character is costed by [`units_of`] instead, so the
/// estimate stays at or above the `cl100k_base` and `o200k_base` counts there.
fn estimate(text: &str) -> usize {
    let units: usize = text.chars().map(units_of).sum();
    units.div_ceil(UNITS_PER_TOKEN)
}

/// One token for any other two byte character (Greek, Cyrillic, Arabic,
/// Hebrew), one and a half for a three byte one (kana, CJK, Hangul, Indic,
/// Thai) and two and a half for a four byte one (emoji, rare CJK).
fn units_of(character: char) -> usize {
    match character.len_utf8() {
        1 => UNITS_PER_ESTIMATED_BYTE,
        2 if character <= LAST_LATIN => 2 * UNITS_PER_ESTIMATED_BYTE,
        2 => UNITS_PER_TOKEN,
        3 => UNITS_PER_TOKEN * 3 / 2,
        _ => UNITS_PER_TOKEN * 5 / 2,
    }
}

fn hash_of(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// Counts the tokens a text costs under a model's tokenizer, and remembers
/// every count it had to run a tokenizer for.
///
/// Models whose name starts with `gpt-4o`, `chatgpt-4o`, `gpt-4.1`, `gpt-4.5`,
/// `gpt-5`, `o1`, `o3` or `o4` are counted with `o200k_base`, and the rest of
/// `gpt-4` and `gpt-3.5` with `cl100k_base`. Those counts are exact and carry
/// no margin.
///
/// Every other model is estimated, `gpt-oss`, Claude, Llama, Mistral and Gemini
/// among them, by [`estimate`]. An estimate is cheap, so only exact counts are
/// cached.
pub struct TokenCounter {
    counts: Mutex<HashMap<Counted, usize>>,
    /// Tokenizer runs so far. Private, so the cache is testable without the
    /// public API growing a hook for it.
    encodes: AtomicU64,
}

impl TokenCounter {
    /// Returns a counter with an empty cache. A tokenizer's tables load on the
    /// first count that needs them.
    pub fn new() -> Self {
        Self {
            counts: Mutex::new(HashMap::new()),
            encodes: AtomicU64::new(0),
        }
    }

    /// Returns what `text` costs under `model`'s tokenizer.
    ///
    /// Counting the same text again under the same tokenizer reads the cache
    /// and runs no tokenizer, so a long chat costs one pass over each message
    /// however many turns it survives.
    pub fn count(&self, model: &str, text: &str) -> usize {
        let Some(encoding) = encoding_of(model) else {
            return estimate(text);
        };
        let counted = Counted {
            encoding,
            hash: hash_of(text),
            bytes: text.len(),
        };
        if let Some(&count) = self.cache().get(&counted) {
            return count;
        }
        let count = self.encode(encoding, text);
        let mut cache = self.cache();
        if cache.len() >= CACHE_LIMIT {
            cache.clear();
        }
        cache.insert(counted, count);
        count
    }

    /// The token ids of `text` under `model`'s tokenizer, or `None` when the
    /// model has no tokenizer here and its counts are estimates.
    pub fn token_ids(&self, model: &str, text: &str) -> Option<Vec<u32>> {
        let bpe = match encoding_of(model)? {
            Encoding::O200kBase => o200k_base_singleton(),
            Encoding::Cl100kBase => cl100k_base_singleton(),
        };
        Some(bpe.encode_ordinary(text))
    }

    fn cache(&self) -> MutexGuard<'_, HashMap<Counted, usize>> {
        self.counts.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn encode(&self, encoding: Encoding, text: &str) -> usize {
        self.encodes.fetch_add(1, Ordering::Relaxed);
        let bpe = match encoding {
            Encoding::O200kBase => o200k_base_singleton(),
            Encoding::Cl100kBase => cl100k_base_singleton(),
        };
        bpe.encode_ordinary(text).len()
    }
}

impl Default for TokenCounter {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::TokenCounter;
    use std::sync::atomic::Ordering;

    const MESSAGE: &str = "Ada leans back and grins. *Again?* she asks.";

    /// Whether a count ran the tokenizer or read the cache is the one claim
    /// here that `count`'s return value cannot carry, so these two reach for
    /// the private tally rather than inventing a public hook for it.
    #[test]
    fn counting_a_message_twice_runs_the_tokenizer_once() {
        let counter = TokenCounter::new();
        let first = counter.count("openai/gpt-4o", MESSAGE);
        let second = counter.count("openai/gpt-4o", MESSAGE);
        assert_eq!(first, second);
        assert_eq!(counter.encodes.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn an_edited_message_is_counted_again() {
        let counter = TokenCounter::new();
        counter.count("openai/gpt-4o", MESSAGE);
        counter.count("openai/gpt-4o", "Ada leans back and frowns.");
        assert_eq!(counter.encodes.load(Ordering::Relaxed), 2);
    }
}
