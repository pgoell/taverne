//! What one match becomes, as the function `runRegexScript` in SillyTavern's
//! `public/scripts/extensions/regex/engine.js` hands to `String.replace`
//! builds it, before its macros are resolved.
//!
//! The replacement is SillyTavern's own syntax, not JavaScript's: `$&` and
//! `` $` `` mean nothing, `{{match}}` is `$0`, and `$n` reads the n-th
//! argument JavaScript passes to a replacer function. Past the groups those
//! are the match's offset and the whole text, so `$n` there yields them too.

use std::sync::LazyLock;

use regex::Regex;

use super::pattern::{Found, Pattern};

/// `{{match}}` in any case, which SillyTavern turns into `$0`.
static MATCH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\{\{match\}\}").expect("the pattern compiles"));

/// A reference in the replacement.
enum Reference<'a> {
    Number(&'a str),
    Name(&'a str),
}

/// `replace` for one match of `pattern` in `text`, or `None` once it would
/// pass `budget` bytes. `trim` takes the script's trim strings out of what a
/// reference yields.
pub(super) fn expand(
    replace: &str,
    found: &Found<'_>,
    text: &str,
    pattern: &Pattern,
    budget: usize,
    trim: &mut dyn FnMut(&str) -> String,
) -> Option<String> {
    let replace = MATCH.replace_all(replace, "$$0");
    let mut out = String::new();
    let mut rest: &str = &replace;
    while let Some(dollar) = rest.find('$') {
        out.push_str(&rest[..dollar]);
        let after = &rest[dollar + 1..];
        match reference(after) {
            Some((reference, length)) => {
                let value = resolve(&reference, found, text, pattern);
                if !value.is_empty() {
                    out.push_str(&trim(&value));
                }
                if out.len() > budget {
                    return None;
                }
                rest = &after[length..];
            }
            None => {
                out.push('$');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    (out.len() <= budget).then_some(out)
}

/// The reference at the start of `after`, the text after a `$`, and how long
/// it is.
fn reference(after: &str) -> Option<(Reference<'_>, usize)> {
    let digits = after
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(after.len());
    if digits > 0 {
        return Some((Reference::Number(&after[..digits]), digits));
    }
    let name = after.strip_prefix('<')?;
    let close = name.find('>')?;
    (close > 0).then(|| (Reference::Name(&name[..close]), close + 2))
}

/// What a reference yields. A falsy value, which includes an offset of 0, is
/// the empty string.
fn resolve(reference: &Reference<'_>, found: &Found<'_>, text: &str, pattern: &Pattern) -> String {
    let group = |number: usize| {
        found
            .captures
            .get(number)
            .map(|m| m.as_str().to_owned())
            .unwrap_or_default()
    };
    match reference {
        Reference::Number(digits) => match digits.parse::<usize>() {
            Ok(number) if number <= pattern.groups => group(number),
            Ok(number) if number == pattern.groups + 1 && found.offset > 0 => {
                found.offset.to_string()
            }
            Ok(number) if number == pattern.groups + 2 => text.to_owned(),
            _ => String::new(),
        },
        Reference::Name(name) => pattern
            .names
            .iter()
            .find(|(known, _)| known == name)
            .map(|(_, number)| group(*number))
            .unwrap_or_default(),
    }
}
