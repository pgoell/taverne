//! A script's find pattern, read the way SillyTavern's `regexFromString` in
//! `public/scripts/utils.js` reads it and run the way JavaScript's
//! `String.prototype.replace` runs a `RegExp`
//! (<https://tc39.es/ecma262/#sec-regexp.prototype-@@replace>).

use fancy_regex::{Captures, Regex, RegexBuilder};

use super::translate::{self, Flags};

/// The steps one search may backtrack before it gives up. A pattern that
/// needs more runs away on its input, and the script leaves the text alone.
pub const STEP_LIMIT: usize = 1_000_000;

/// The flags `regexFromString` lets through to the `RegExp` constructor.
const KNOWN_FLAGS: &str = "gmixXsuUAJ";

/// The flags among those that JavaScript has no meaning for, so the
/// constructor throws.
const FOREIGN_FLAGS: &str = "xXUAJ";

/// A compiled find pattern.
#[derive(Debug)]
pub(super) struct Pattern {
    regex: Regex,
    /// `g`: every match is replaced, not only the first.
    global: bool,
    pub groups: usize,
    pub names: Vec<(String, usize)>,
}

/// One match: the text of the match and of each group, where it starts in
/// UTF-16 code units, and the groups by name.
pub(super) struct Found<'t> {
    pub captures: Captures<'t, str>,
    pub offset: usize,
}

/// A search that took more steps than [`STEP_LIMIT`].
#[derive(Debug)]
pub(super) struct RanAway;

impl Pattern {
    /// The pattern `source` stands for, or `None` where JavaScript's
    /// constructor would throw.
    ///
    /// `/body/flags` is read as a body and flags. Anything else, and a source
    /// whose flags are not ones `regexFromString` knows, is a body with no
    /// flags.
    pub fn parse(source: &str) -> Option<Self> {
        let (body, flags) = split(source)?;
        let valid = !flags.is_empty()
            && flags.chars().all(|c| KNOWN_FLAGS.contains(c))
            && flags
                .chars()
                .enumerate()
                .all(|(at, c)| !flags[..at].contains(c));
        let (body, flags) = if flags.is_empty() || valid {
            (body, flags)
        } else {
            (source, "")
        };
        if flags.chars().any(|c| FOREIGN_FLAGS.contains(c)) {
            return None;
        }
        let has = |flag| flags.contains(flag);
        let translated = translate::translate(
            body,
            Flags {
                unicode: has('u'),
                dot_all: has('s'),
            },
        )
        .ok()?;
        let regex = RegexBuilder::new(&translated.pattern)
            .case_insensitive(has('i'))
            .multi_line(has('m'))
            .backtrack_limit(STEP_LIMIT)
            .build()
            .ok()?;
        Some(Self {
            regex,
            global: has('g'),
            groups: translated.groups,
            names: translated.names,
        })
    }

    /// The matches `replace` would replace in `text`: the first, or with `g`
    /// every one, stepping past an empty match by one character as
    /// `AdvanceStringIndex` does.
    pub fn matches<'t>(&self, text: &'t str) -> Result<Vec<Found<'t>>, RanAway> {
        let mut found = Vec::new();
        let mut at = 0;
        let mut counted = (0, 0);
        while at <= text.len() {
            let Some(captures) = self
                .regex
                .captures_from_pos(text, at)
                .map_err(|_| RanAway)?
            else {
                break;
            };
            let whole = captures.get(0).map_or(at..at, |m| m.range());
            let offset = counted.1 + text[counted.0..whole.start].encode_utf16().count();
            counted = (whole.start, offset);
            found.push(Found { captures, offset });
            if !self.global {
                break;
            }
            at = if whole.is_empty() {
                whole.end + text[whole.end..].chars().next().map_or(1, char::len_utf8)
            } else {
                whole.end
            };
        }
        Ok(found)
    }
}

/// The body and the flags of `source`, as `regexFromString` takes them from
/// the match of `/(\/?)(.+)\1([a-z]*)/i`, or `None` where that finds no
/// match. The dot stops at a line terminator, so only the first line that has
/// text counts.
fn split(source: &str) -> Option<(&str, &str)> {
    let terminator = |c: char| matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}');
    let start = source.find(|c: char| !terminator(c))?;
    let line_end = source[start..]
        .find(terminator)
        .map_or(source.len(), |end| start + end);
    let line = &source[start..line_end];
    if let Some(inner) = line.strip_prefix('/') {
        let closing = inner
            .char_indices()
            .skip(1)
            .filter(|(_, c)| *c == '/')
            .map(|(at, _)| at)
            .last();
        if let Some(closing) = closing {
            let after = &inner[closing + 1..];
            let flags_end = after
                .find(|c: char| !c.is_ascii_alphabetic())
                .unwrap_or(after.len());
            return Some((&inner[..closing], &after[..flags_end]));
        }
    }
    Some((line, ""))
}
