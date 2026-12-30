//! The text an entry's keys are looked for in, as SillyTavern's
//! `WorldInfoBuffer` and `matchKeys` build and search it
//! (<https://github.com/SillyTavern/SillyTavern/blob/release/public/scripts/world-info.js>).

use std::cell::RefCell;
use std::collections::HashMap;

use regex::{Regex, RegexBuilder};

use crate::prompt::world_info::book::{Entry, Source};

/// `MAX_SCAN_DEPTH`: the most messages any entry may scan.
const MAX_DEPTH: usize = 1000;

/// The flags `parseRegexFromString` takes after a key's closing slash.
const FLAGS: &str = "gimsuy";

/// Everything an entry's keys may be looked for in: the chat newest first, the
/// texts outside it that an entry may name, and the content of the entries the
/// pass has already activated.
pub(super) struct Buffer {
    /// The messages, newest first, joined; `ends[n]` is where the newest `n`
    /// of them end.
    messages: String,
    ends: Vec<usize>,
    /// The texts outside the chat, each under the [`Source`] that names it, in
    /// the order `WorldInfoBuffer.get` appends them.
    sources: Vec<(Source, String)>,
    /// `#recurseBuffer`: the content of the entries activated so far, which a
    /// recursion pass scans along with the messages.
    recursed: Vec<String>,
    /// `#skew`: how far "min activations" has widened the global scan depth.
    skew: usize,
    /// Each `/pattern/flags` key compiled once for the whole activation, or
    /// `None` when it is no regular expression.
    regexes: RefCell<HashMap<String, Option<Regex>>>,
}

/// The text one entry scans, held in both cases so that each of its keys is
/// compared without folding the text again.
pub(super) struct Haystack<'a> {
    plain: String,
    folded: String,
    regexes: &'a RefCell<HashMap<String, Option<Regex>>>,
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
    /// scanned, and the texts outside the chat an entry may name. The order of
    /// the messages never changes a match, because a key is looked for in the
    /// join of them; it decides only which messages a scan depth reaches.
    pub(super) fn new(
        messages: impl Iterator<Item = String>,
        sources: Vec<(Source, String)>,
    ) -> Self {
        let mut buffer = Self {
            messages: String::new(),
            ends: vec![0],
            sources,
            recursed: Vec::new(),
            skew: 0,
            regexes: RefCell::default(),
        };
        for (at, message) in messages.take(MAX_DEPTH).enumerate() {
            if at > 0 {
                buffer.messages.push('\n');
            }
            buffer.messages.push_str(&message);
            buffer.ends.push(buffer.messages.len());
        }
        buffer
    }

    /// The text `entry` scans: the newest messages its depth reaches, then the
    /// sources it names, then the recursion buffer.
    ///
    /// A depth of zero reaches nothing at all, not even a named source or the
    /// recursion buffer, as `WorldInfoBuffer.get`'s early return has it. The
    /// recursion buffer also stays out of a "min activations" pass, so that
    /// widening the depth cannot activate an entry the content of another
    /// entry already matched.
    pub(super) fn haystack(
        &self,
        entry: &Entry,
        scan_depth: usize,
        min_activations: bool,
    ) -> Haystack<'_> {
        let depth = entry.scan_depth.unwrap_or(self.depth(scan_depth));
        let mut plain = String::new();
        if depth > 0 {
            let reached = depth.min(self.ends.len() - 1);
            plain.push_str(&self.messages[..self.ends[reached]]);
            for named in &entry.sources {
                let found = self.sources.iter().find(|(source, _)| source == named);
                if let Some((_, text)) = found.filter(|(_, text)| !text.is_empty()) {
                    push_line(&mut plain, text);
                }
            }
            if !min_activations {
                for text in &self.recursed {
                    push_line(&mut plain, text);
                }
            }
        }
        Haystack {
            folded: plain.to_lowercase(),
            plain,
            regexes: &self.regexes,
        }
    }

    /// `addRecurse`: puts the content of the entries one pass activated where
    /// the next pass scans it.
    pub(super) fn recurse(&mut self, text: String) {
        self.recursed.push(text);
    }

    /// `hasRecurse`.
    pub(super) fn has_recursed(&self) -> bool {
        !self.recursed.is_empty()
    }

    /// `advanceScan`: widens the global scan depth by one message, which is
    /// how "min activations" reaches further back.
    pub(super) fn advance(&mut self) {
        self.skew += 1;
    }

    /// `getDepth`: the global scan depth with the skew that
    /// [`Buffer::advance`] has built up.
    pub(super) fn depth(&self, scan_depth: usize) -> usize {
        scan_depth.saturating_add(self.skew)
    }
}

fn push_line(text: &mut String, line: &str) {
    if !text.is_empty() {
        text.push('\n');
    }
    text.push_str(line);
}

impl Haystack<'_> {
    /// Whether `needle` is in the text.
    ///
    /// A key written as `/pattern/flags` is a regular expression and overrides
    /// every matching setting, as `matchKeys` has it. Rust's `regex` reads
    /// `\w`, `\d` and `\b` as Unicode classes where JavaScript without its `u`
    /// flag keeps them to ASCII, and it takes no backreference or lookaround,
    /// in which case the key stays plain text.
    ///
    /// A plain key of one word matches on word boundaries when `whole_words`
    /// is set, and a key of several words always matches as a substring.
    ///
    /// A key that resolved to nothing matches nothing, which is what
    /// `checkWorldInfo`'s `substituted && matchKeys(...)` comes to.
    pub(super) fn matches(&self, needle: &str, matching: Matching) -> bool {
        if needle.is_empty() {
            return false;
        }
        if let Some(matched) = self.regex_match(needle) {
            return matched;
        }
        let (text, key) = if matching.case_sensitive {
            (&self.plain, needle.to_owned())
        } else {
            (&self.folded, needle.to_lowercase())
        };
        if matching.whole_words && key.split_whitespace().count() == 1 {
            return whole_word(text, &key);
        }
        text.contains(&key)
    }

    /// Whether the text matches `needle` read as a regular expression, or
    /// `None` when `needle` is no regular expression.
    fn regex_match(&self, needle: &str) -> Option<bool> {
        if !needle.starts_with('/') {
            return None;
        }
        let mut regexes = self.regexes.borrow_mut();
        if !regexes.contains_key(needle) {
            regexes.insert(needle.to_owned(), regex_key(needle));
        }
        Some(regexes[needle].as_ref()?.is_match(&self.plain))
    }

    /// How many of `keys` the text holds, which `getScore` adds up to rank an
    /// inclusion group's entries.
    pub(super) fn score(&self, keys: &[String], matching: Matching) -> usize {
        keys.iter()
            .filter(|key| self.matches(key, matching))
            .count()
    }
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
