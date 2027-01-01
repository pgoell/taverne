//! A script's find pattern, read the way SillyTavern's `regexFromString` in
//! `public/scripts/utils.js` reads it and run the way JavaScript's
//! `String.prototype.replace` runs a `RegExp`
//! (<https://tc39.es/ecma262/#sec-regexp.prototype-@@replace>).

use std::collections::HashMap;

use fancy_regex::{Captures, Regex, RegexBuilder};

use super::scripts::MAX_OUTPUT_BYTES;
use super::translate::{self, Flags};

/// The steps one search may backtrack before it gives up. A pattern that
/// needs more runs away on its input, and the script leaves the text alone.
pub const STEP_LIMIT: usize = 1_000_000;

/// The most matches and groups, counted together, one search keeps. A pattern
/// that matches the empty string would otherwise keep one for every character.
pub const CAPTURE_LIMIT: usize = 1 << 18;

/// The flags `regexFromString` lets through to the `RegExp` constructor.
const KNOWN_FLAGS: &str = "gmixXsuUAJ";

/// The flags among those that JavaScript has no meaning for, so the
/// constructor throws.
const FOREIGN_FLAGS: &str = "xXUAJ";

/// A compiled find pattern.
#[derive(Debug)]
pub struct Pattern {
    regex: Regex,
    /// `g`: every match is replaced, not only the first.
    global: bool,
    pub(super) groups: usize,
    pub(super) names: HashMap<String, usize>,
}

/// One match: the text of the match and of each group, where it starts in
/// UTF-16 code units, and the groups by name.
pub(super) struct Found<'t> {
    pub captures: Captures<'t, str>,
    pub offset: usize,
}

/// A search that took more steps than [`STEP_LIMIT`] or found more than
/// [`CAPTURE_LIMIT`].
#[derive(Debug)]
pub(super) struct RanAway;

impl Pattern {
    /// The pattern `source` stands for, or `None` where JavaScript's
    /// constructor would throw.
    ///
    /// `/body/flags` is read as a body and flags. Anything else, and a source
    /// whose flags are not ones `regexFromString` knows, is a body with no
    /// flags.
    #[must_use]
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
    pub(super) fn matches<'t>(&self, text: &'t str) -> Result<Vec<Found<'t>>, RanAway> {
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
            if (found.len() + 1) * (self.groups + 1) > CAPTURE_LIMIT {
                return Err(RanAway);
            }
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

impl Pattern {
    /// Whether the pattern matches anywhere in `text`, which is JavaScript's
    /// `RegExp.prototype.test`. A search that runs away counts as no match.
    #[must_use]
    pub fn test(&self, text: &str) -> bool {
        self.regex.is_match(text).unwrap_or(false)
    }

    /// `g`: whether every match counts, not only the first.
    #[must_use]
    pub fn is_global(&self) -> bool {
        self.global
    }

    /// The groups of each match: the whole match first, then one entry per
    /// capturing group, which is `None` where the group matched nothing.
    /// `None` for a search that ran away and for groups that hold more than
    /// [`MAX_OUTPUT_BYTES`] together.
    #[must_use]
    pub fn groups_in(&self, text: &str) -> Option<Vec<Vec<Option<String>>>> {
        let found = self.matches(text).ok()?;
        let groups = |one: &Found<'_>| -> Vec<Option<std::ops::Range<usize>>> {
            (0..=self.groups)
                .map(|at| one.captures.get(at).map(|group| group.range()))
                .collect()
        };
        let held: usize = found
            .iter()
            .flat_map(groups)
            .flatten()
            .map(|group| group.len())
            .sum();
        if held > MAX_OUTPUT_BYTES {
            return None;
        }
        let owned = |group: Option<std::ops::Range<usize>>| group.map(|at| text[at].to_owned());
        Some(
            found
                .iter()
                .map(|one| groups(one).into_iter().map(owned).collect())
                .collect(),
        )
    }

    /// `text` with each match replaced by `with`, which may hold `$1`,
    /// `$<name>`, `$&`, `` $` `` and `$'` as JavaScript's
    /// `String.prototype.replace` reads them. `None` when the search runs away
    /// or the answer would pass [`MAX_OUTPUT_BYTES`].
    #[must_use]
    pub fn replace_in(&self, text: &str, with: &str) -> Option<String> {
        let found = self.matches(text).ok()?;
        let mut out = String::new();
        let mut last = 0;
        for one in &found {
            let whole = one.captures.get(0)?;
            push_within(&mut out, text.get(last..whole.start())?)?;
            let budget = MAX_OUTPUT_BYTES - out.len();
            let mut keep = |value: &str| value.to_owned();
            out.push_str(&super::replace::expand(
                with, one, text, self, budget, &mut keep,
            )?);
            last = whole.end();
        }
        push_within(&mut out, text.get(last..)?)?;
        Some(out)
    }
}

/// Adds `part` to `out`, or answers `None` where that would pass
/// [`MAX_OUTPUT_BYTES`].
pub(super) fn push_within(out: &mut String, part: &str) -> Option<()> {
    (out.len() + part.len() <= MAX_OUTPUT_BYTES).then(|| out.push_str(part))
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
