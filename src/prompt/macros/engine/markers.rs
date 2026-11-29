use super::super::registry::ELSE_MARKER;

/// Rewrites what SillyTavern's two pre-processors rewrite, before the parser
/// sees the text (`MacroEngine.js`, `#registerCorePreProcessors`).
pub(super) fn prepare(text: &str) -> String {
    legacy_markers(&legacy_time(text))
}

/// Takes out what SillyTavern's post-processors take out, once every macro has
/// answered (`MacroEngine.js`, `#registerCorePostProcessors`).
pub(super) fn finish(text: &str) -> String {
    drop_trim_markers(&unescape_braces(text)).replace(ELSE_MARKER, "")
}

/// Rewrites `{{time_UTC+2}}`, which SillyTavern's parser never sees, into the
/// `{{time::UTC+2}}` its `{{time}}` macro takes. This runs before
/// [`legacy_markers`], as SillyTavern's own two pre-processors do, and the
/// offset `{{pick}}` seeds on counts from the text both have rewritten.
///
/// The offset travels as it was written, down to its case, so `{{time_utc+2}}`
/// arrives at a macro whose own pattern wants `UTC` and answers the local time.
fn legacy_time(text: &str) -> String {
    const OPEN: &str = "{{time_";
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = find_ignoring_case(rest, OPEN) {
        out.push_str(&rest[..at]);
        let after = &rest[at + OPEN.len()..];
        match utc_spec(after) {
            Some(spec) => {
                out.push_str("{{time::");
                out.push_str(spec);
                out.push_str("}}");
                rest = &after[spec.len() + 2..];
            }
            None => {
                out.push_str(OPEN);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// The `UTC±(offset)` that `{{time_` opens, when `}}` closes it right after.
fn utc_spec(text: &str) -> Option<&str> {
    const UTC: usize = 3;
    if !text.get(..UTC)?.eq_ignore_ascii_case("UTC") {
        return None;
    }
    let signed = text[UTC..].strip_prefix(['+', '-'])?;
    let digits = signed.len()
        - signed
            .trim_start_matches(|byte: char| byte.is_ascii_digit())
            .len();
    let end = UTC + 1 + digits;
    if digits == 0 || !text[end..].starts_with("}}") {
        return None;
    }
    Some(&text[..end])
}

/// Rewrites the markers SillyTavern kept from before it had macros, so they go
/// through the engine as the macros they stand for.
fn legacy_markers(text: &str) -> String {
    const MARKERS: [(&str, &str); 5] = [
        ("<USER>", "{{user}}"),
        ("<BOT>", "{{char}}"),
        ("<CHAR>", "{{char}}"),
        ("<GROUP>", "{{group}}"),
        ("<CHARIFNOTGROUP>", "{{charIfNotGroup}}"),
    ];
    MARKERS
        .iter()
        .fold(text.to_owned(), |text, (marker, call)| {
            replace_ignoring_case(&text, marker, call)
        })
}

fn replace_ignoring_case(text: &str, needle: &str, with: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = find_ignoring_case(rest, needle) {
        out.push_str(&rest[..at]);
        out.push_str(with);
        rest = &rest[at + needle.len()..];
    }
    out.push_str(rest);
    out
}

/// Only for an all-ASCII needle, so that a hit always lands on a character
/// boundary.
fn find_ignoring_case(text: &str, needle: &str) -> Option<usize> {
    text.as_bytes()
        .windows(needle.len())
        .position(|window| window.eq_ignore_ascii_case(needle.as_bytes()))
}

/// Takes the backslash off `\{` and `\}`. SillyTavern does this after resolving,
/// because `\{\{` never looked like a macro opener to the parser in the first
/// place, so only the backslashes are left to remove.
fn unescape_braces(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('\\') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        if after.starts_with('{') || after.starts_with('}') {
            out.push_str(&after[..1]);
            rest = &after[1..];
        } else {
            out.push('\\');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

const MARKER: &str = "{{trim}}";

/// Removes every `{{trim}}` left in the text, with the newlines on both sides.
///
/// `{{trim}}` reaches past its own braces, which the engine cannot express, so
/// SillyTavern has the macro write itself back and strips it here instead. This
/// runs after unescaping, so a `{{trim}}` written as `\{\{trim\}\}` to get past
/// the parser disappears here, and so does one that a macro returned.
fn drop_trim_markers(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut kept = 0;
    while let Some(found) = find_marker(text, kept) {
        out.push_str(&text[kept..newlines_before(text, found, kept)]);
        kept = newlines_after(text, found + MARKER.len());
    }
    out.push_str(&text[kept..]);
    out
}

fn find_marker(text: &str, from: usize) -> Option<usize> {
    text[from..].match_indices("{{").find_map(|(at, _)| {
        let start = from + at;
        text[start..]
            .get(..MARKER.len())
            .filter(|found| found.eq_ignore_ascii_case(MARKER))
            .map(|_| start)
    })
}

fn newlines_before(text: &str, mut at: usize, floor: usize) -> usize {
    let bytes = text.as_bytes();
    while at > floor && bytes[at - 1] == b'\n' {
        at -= 1;
        if at > floor && bytes[at - 1] == b'\r' {
            at -= 1;
        }
    }
    at
}

fn newlines_after(text: &str, mut at: usize) -> usize {
    let bytes = text.as_bytes();
    loop {
        let after_cr = if bytes.get(at) == Some(&b'\r') {
            at + 1
        } else {
            at
        };
        if bytes.get(after_cr) != Some(&b'\n') {
            return at;
        }
        at = after_cr + 1;
    }
}
