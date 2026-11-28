//! Looking a key up in the newest messages, as SillyTavern's
//! `WorldInfoBuffer` and `matchKeys` do
//! (<https://github.com/SillyTavern/SillyTavern/blob/release/public/scripts/world-info.js>).

use regex::{Regex, RegexBuilder};

/// `MAX_SCAN_DEPTH`: the most messages any entry may scan.
const MAX_DEPTH: usize = 1000;

/// The flags `parseRegexFromString` takes after a key's closing slash.
const FLAGS: &str = "gimsuy";

/// The messages a key is looked for in, newest first, as one text and as its
/// lowercase twin. Both are built once, so an entry of its own scan depth or
/// case takes a slice rather than another pass over the chat.
pub(super) struct Buffer {
    plain: String,
    folded: String,
    plain_ends: Vec<usize>,
    folded_ends: Vec<usize>,
}

/// The text of one scan depth, in both cases.
#[derive(Clone, Copy)]
pub(super) struct Haystack<'a> {
    plain: &'a str,
    folded: &'a str,
}

/// How a plain key is compared, from the entry's own fields or the global
/// settings.
#[derive(Clone, Copy)]
pub(super) struct Matching {
    pub(super) case_sensitive: bool,
    pub(super) whole_words: bool,
}

impl Buffer {
    /// Takes the messages newest first, already formatted the way they are
    /// scanned. Their order never changes a match, because a key is looked for
    /// in the join of them; it decides only which messages a scan depth
    /// reaches.
    pub(super) fn new(messages: impl Iterator<Item = String>) -> Self {
        let mut buffer = Self {
            plain: String::new(),
            folded: String::new(),
            plain_ends: vec![0],
            folded_ends: vec![0],
        };
        for (at, message) in messages.take(MAX_DEPTH).enumerate() {
            if at > 0 {
                buffer.plain.push('\n');
                buffer.folded.push('\n');
            }
            buffer.plain.push_str(&message);
            buffer.folded.push_str(&message.to_lowercase());
            buffer.plain_ends.push(buffer.plain.len());
            buffer.folded_ends.push(buffer.folded.len());
        }
        buffer
    }

    /// The newest `depth` messages. A depth of zero reaches no message, which
    /// is what leaves an entry to its constant flag alone.
    pub(super) fn haystack(&self, depth: usize) -> Haystack<'_> {
        let reached = depth.min(self.plain_ends.len() - 1);
        Haystack {
            plain: &self.plain[..self.plain_ends[reached]],
            folded: &self.folded[..self.folded_ends[reached]],
        }
    }
}

/// Whether `needle` is in `haystack`.
///
/// A key written as `/pattern/flags` is a regular expression and overrides
/// every matching setting, as `matchKeys` has it. Rust's `regex` reads `\w`,
/// `\d` and `\b` as Unicode classes where JavaScript without its `u` flag
/// keeps them to ASCII, and it takes no backreference or lookaround, in which
/// case the key stays plain text.
///
/// A plain key of one word matches on word boundaries when `whole_words` is
/// set, and a key of several words always matches as a substring.
pub(super) fn matches(haystack: Haystack<'_>, needle: &str, matching: Matching) -> bool {
    if let Some(pattern) = regex_key(needle) {
        return pattern.is_match(haystack.plain);
    }
    let (text, key) = if matching.case_sensitive {
        (haystack.plain, needle.to_owned())
    } else {
        (haystack.folded, needle.to_lowercase())
    };
    if matching.whole_words && key.split_whitespace().count() == 1 {
        return whole_word(text, &key);
    }
    text.contains(&key)
}

/// Whether `key` stands in `text` with no word character on either side.
fn whole_word(text: &str, key: &str) -> bool {
    text.match_indices(key).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + key.len()..].chars().next();
        !before.is_some_and(word_char) && !after.is_some_and(word_char)
    })
}

/// JavaScript's `\w` outside Unicode mode: `[A-Za-z0-9_]` and nothing else
/// (ECMA-262, `CharacterClassEscape`).
fn word_char(letter: char) -> bool {
    letter.is_ascii_alphanumeric() || letter == '_'
}

/// The regular expression a key of the form `/pattern/flags` stands for, as
/// `parseRegexFromString` reads it. An unescaped slash outside a character
/// class ends the pattern, so a key that carries one is no regular expression.
fn regex_key(needle: &str) -> Option<Regex> {
    let (pattern, flags) = needle.strip_prefix('/')?.rsplit_once('/')?;
    if pattern.is_empty() || !flags.chars().all(|flag| FLAGS.contains(flag)) {
        return None;
    }
    if loose_slash(pattern) {
        return None;
    }
    RegexBuilder::new(pattern)
        .case_insensitive(flags.contains('i'))
        .multi_line(flags.contains('m'))
        .dot_matches_new_line(flags.contains('s'))
        .build()
        .ok()
}

fn loose_slash(pattern: &str) -> bool {
    let mut letters = pattern.chars();
    let mut in_class = false;
    while let Some(letter) = letters.next() {
        match letter {
            '\\' => {
                letters.next();
            }
            '[' => in_class = true,
            ']' => in_class = false,
            '/' if !in_class => return true,
            _ => {}
        }
    }
    false
}
