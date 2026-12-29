//! Auto-repairs common LLM formatting mistakes on finished AI replies before
//! they are saved, so broken colour tags, unclosed HTML containers, or
//! malformed Markdown do not stay in chat history and teach the model to repeat
//! them on later turns.

mod speech;
#[cfg(test)]
mod tests;

use std::sync::LazyLock;

use fancy_regex::Regex as FancyRegex;
use regex::Regex;

use speech::{is_colour_tag, repair_speech_tags};

static OUTER_FENCE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([`~]{3,})[ \t]*(?:markdown|md)[ \t]*\r?\n").expect("valid"));
static FENCE_OPEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^ {0,3}(`{3,}|~{3,})").expect("valid"));
static INLINE_CODE: LazyLock<FancyRegex> =
    LazyLock::new(|| FancyRegex::new(r"(`+)([^`\n]+?)\1").expect("valid"));
static STYLE_OPEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)<style\b[^>]*>").expect("valid"));
static STYLE_CLOSE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)</style\s*>").expect("valid"));
static STYLE_BLOCK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<style\b[^>]*>[\s\S]*?</style\s*>").expect("valid"));
static UNCLOSED_SUMMARY: LazyLock<FancyRegex> = LazyLock::new(|| {
    FancyRegex::new(r"(?i)(<summary\b[^>]*>)([^\n<]+?)(?=\n|</?details\b|$)").expect("valid")
});
static SINGLE_LINE_OPEN_TAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<([A-Za-z][\w:-]*)([ \t]+[^>\n]+)(/?>)").expect("valid"));
static BACKSLASH_TAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\\<(/?)([A-Za-z][\w:-]*)\\>").expect("valid"));
static ENTITY_TAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"&lt;(/?)([A-Za-z][\w:-]*)&gt;").expect("valid"));
static DOUBLED_QUOTES: LazyLock<FancyRegex> = LazyLock::new(|| {
    FancyRegex::new(r#"(^|[\s(>])""([^"\n]+?)""(?=$|[\s<.,!?;:)\-—–])"#).expect("valid")
});
static LEADING_TAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:<[A-Za-z][\w:-]*>[ \t]*)*").expect("valid"));
static ORPHAN_QUOTE_BODY: LazyLock<FancyRegex> = LazyLock::new(|| {
    FancyRegex::new(r#"^([^"“<\n]{2,}?[.!?…,—–])"(?=[ \t]+\S|</[A-Za-z])"#).expect("valid")
});
static PADDED_BOLD: LazyLock<FancyRegex> = LazyLock::new(|| {
    FancyRegex::new(
        r#"(^|[\s(>\["“'‘])(\*\*)[ \t]+([^*\n]+?)[ \t]+(\*\*)(?=$|[\s<.,!?;:)\]'"”’\-—–])"#,
    )
    .expect("valid")
});
static PADDED_ITALIC: LazyLock<FancyRegex> = LazyLock::new(|| {
    FancyRegex::new(
        r#"(^|[\s(>\["“'‘])(\*)[ \t]+([^\s*\d][^*\n]*?[^\s*])[ \t]+(\*)(?=$|[\s<.,!?;:)\]'"”’\-—–])"#,
    )
    .expect("valid")
});
static MISMATCH_BOLD: LazyLock<FancyRegex> = LazyLock::new(|| {
    FancyRegex::new(
        r#"(^|[\s(>\["“'‘])\*\*([^\s*][^*\n]*?[^\s*])\*(?!\*)(?=$|[\s<.,!?;:)\]'"”’\-—–])"#,
    )
    .expect("valid")
});
static MISMATCH_ITALIC: LazyLock<FancyRegex> = LazyLock::new(|| {
    FancyRegex::new(
        r#"(^|[\s(>\["“'‘])(?<!\*)\*([^\s*][^*\n]*?[^\s*])\*\*(?!\*)(?=$|[\s<.,!?;:)\]'"”’\-—–])"#,
    )
    .expect("valid")
});
static STUCK_ITALIC_PUNCT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(\*[^\n*]+?["”'’!?.,—–])\*([A-Za-z])"#).expect("valid"));
static LEADING_UNCLOSED_ITALIC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^([ \t]*\*[^*\n]+?[.!?…—–,])([ \t]+(?:<[A-Za-z][\w:-]*>)?["“])"#).expect("valid")
});
static HTML_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]+>").expect("valid"));
static STAR_BULLET: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[ \t]*\*[ \t]+\S").expect("valid"));
static BULLET_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[ \t]*(?:[-*+•]|\d{1,3}[.)])[ \t]+").expect("valid"));
static CONTAINER_DETAILS_OPEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)<details[\s/>]").expect("valid"));
static CONTAINER_DETAILS_CLOSE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)</details\s*>").expect("valid"));
static CONTAINER_STATES_OPEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)<internal_states[\s/>]").expect("valid"));
static CONTAINER_STATES_CLOSE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)</internal_states\s*>").expect("valid"));

static BLANK_LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\n[ \t]*\n").expect("valid"));

/// Repairs common LLM formatting mistakes in a saved AI reply while leaving
/// fenced code blocks, inline code spans, and `<style>` blocks intact. When
/// `complete` is false (e.g. a reply cut off on length or stopped), trailing
/// open constructs at EOF stay open so a subsequent Continue lands inside them.
pub(super) fn repair_reply(text: &str, complete: bool) -> String {
    if text.is_empty() {
        return String::new();
    }
    let unwrapped = if complete {
        unwrap_outer_fence(text)
    } else {
        text.to_owned()
    };
    let repaired: Vec<Segment> = split_fences(&unwrapped, complete)
        .into_iter()
        .map(|segment| match segment {
            Segment::Fence(body) => Segment::Fence(body),
            Segment::Prose(body) => Segment::Prose(repair_prose_segment(&body, complete)),
        })
        .collect();
    let joined = repaired
        .iter()
        .map(|segment| match segment {
            Segment::Fence(body) | Segment::Prose(body) => body.as_str(),
        })
        .collect::<Vec<_>>()
        .join("\n");
    append_missing_containers(joined, &repaired, complete)
}

enum Segment {
    Prose(String),
    Fence(String),
}

fn should_unescape_tag(name: &str) -> bool {
    is_colour_tag(name)
        || matches!(
            name.to_ascii_lowercase().as_str(),
            "internal_states" | "details" | "summary"
        )
}

fn is_closing_fence(line: &str, ch: char, len: usize) -> bool {
    let trimmed = line.trim_end_matches([' ', '\t']);
    let spaces = trimmed.bytes().take_while(|&b| b == b' ').count();
    if spaces > 3 {
        return false;
    }
    let rest = &trimmed[spaces..];
    rest.len() >= len && rest.chars().all(|c| c == ch)
}

fn unwrap_outer_fence(text: &str) -> String {
    let trimmed = text.trim();
    let Some(opened) = OUTER_FENCE.captures(trimmed) else {
        return text.to_owned();
    };
    let fence = &opened[1];
    let Some(ch) = fence.chars().next() else {
        return text.to_owned();
    };
    let rest = &trimmed[opened.get(0).map_or(0, |m| m.end())..];
    let lines: Vec<&str> = rest.lines().collect();
    let Some((&last, body)) = lines.split_last() else {
        return text.to_owned();
    };
    if !is_closing_fence(last, ch, fence.len())
        || body.iter().any(|l| is_closing_fence(l, ch, fence.len()))
    {
        return text.to_owned();
    }
    body.join("\n")
}

fn split_fences(text: &str, complete: bool) -> Vec<Segment> {
    let mut segments = Vec::new();
    let mut buffer: Vec<String> = Vec::new();
    let mut open: Option<(String, char, usize)> = None;
    for line in text.split('\n') {
        if let Some((_, ch, len)) = &open {
            buffer.push(line.to_owned());
            if is_closing_fence(line, *ch, *len) {
                segments.push(Segment::Fence(buffer.join("\n")));
                buffer.clear();
                open = None;
            }
            continue;
        }
        if let Some(found) = FENCE_OPEN.captures(line) {
            if !buffer.is_empty() {
                segments.push(Segment::Prose(buffer.join("\n")));
                buffer.clear();
            }
            let mark = found[1].to_owned();
            let ch = mark.chars().next().unwrap_or('`');
            let len = mark.len();
            open = Some((mark, ch, len));
            buffer.push(line.to_owned());
            continue;
        }
        buffer.push(line.to_owned());
    }
    if let Some((mark, _, _)) = open {
        if complete {
            buffer.push(mark);
        }
        segments.push(Segment::Fence(buffer.join("\n")));
    } else if !buffer.is_empty() {
        segments.push(Segment::Prose(buffer.join("\n")));
    }
    segments
}

fn outside_fancy(
    text: &str,
    pattern: &FancyRegex,
    mut transform: impl FnMut(&str) -> String,
) -> String {
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    for found in pattern.find_iter(text).flatten() {
        if found.start() > cursor {
            out.push_str(&transform(&text[cursor..found.start()]));
        }
        out.push_str(found.as_str());
        cursor = found.end();
    }
    if cursor < text.len() {
        out.push_str(&transform(&text[cursor..]));
    }
    out
}

fn outside_regex(text: &str, pattern: &Regex, mut transform: impl FnMut(&str) -> String) -> String {
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    for found in pattern.find_iter(text) {
        if found.start() > cursor {
            out.push_str(&transform(&text[cursor..found.start()]));
        }
        out.push_str(found.as_str());
        cursor = found.end();
    }
    if cursor < text.len() {
        out.push_str(&transform(&text[cursor..]));
    }
    out
}

fn repair_unclosed_comment(text: &str, complete: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    while cursor < text.len() {
        let Some(rel_open) = text[cursor..].find("<!--") else {
            out.push_str(&text[cursor..]);
            break;
        };
        let open = cursor + rel_open;
        if let Some(rel_close) = text[open + 4..].find("-->") {
            let end = open + 4 + rel_close + 3;
            out.push_str(&text[cursor..end]);
            cursor = end;
            continue;
        }
        match text[open + 4..].find('\n') {
            Some(rel_nl) => {
                let nl = open + 4 + rel_nl;
                out.push_str(&text[cursor..nl]);
                out.push_str(" -->");
                cursor = nl;
            }
            None => {
                out.push_str(&text[cursor..]);
                if complete {
                    out.push_str(" -->");
                }
                break;
            }
        }
    }
    out
}

fn repair_unclosed_style(text: &str, complete: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    while let Some(opened) = STYLE_OPEN.find_at(text, cursor) {
        let after_open = opened.end();
        if let Some(closed) = STYLE_CLOSE.find_at(text, after_open) {
            out.push_str(&text[cursor..closed.end()]);
            cursor = closed.end();
            continue;
        }
        let rest = &text[after_open..];
        let close_at = rest
            .rfind('}')
            .filter(|&brace| complete || BLANK_LINE.is_match(&rest[brace + 1..]));
        if let Some(last_brace) = close_at {
            let cut = after_open + last_brace + 1;
            out.push_str(&text[cursor..cut]);
            out.push_str("</style>");
            out.push_str(&text[cut..]);
        } else if complete {
            out.push_str(&text[cursor..opened.start()]);
            out.push_str(rest);
        } else {
            out.push_str(&text[cursor..]);
        }
        return out;
    }
    out.push_str(&text[cursor..]);
    out
}

fn repair_unclosed_summary(text: &str, complete: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    for found in UNCLOSED_SUMMARY.captures_iter(text).flatten() {
        let Some(whole) = found.get(0) else { continue };
        out.push_str(&text[cursor..whole.start()]);
        let tail = &text[whole.end()..];
        let already_closed = tail.len() >= 10 && tail[..10].eq_ignore_ascii_case("</summary>");
        out.push_str(whole.as_str());
        if !already_closed && (complete || !tail.is_empty()) {
            out.push_str("</summary>");
        }
        cursor = whole.end();
    }
    out.push_str(&text[cursor..]);
    out
}

fn unclosed_attr_quote(attrs: &str) -> Option<char> {
    let mut quote: Option<char> = None;
    let mut saw_equals = false;
    for ch in attrs.chars() {
        if let Some(open) = quote {
            if ch == open {
                quote = None;
            }
        } else if ch == '=' {
            saw_equals = true;
        } else if (ch == '"' || ch == '\'') && saw_equals {
            quote = Some(ch);
            saw_equals = false;
        } else if ch != ' ' && ch != '\t' {
            saw_equals = false;
        }
    }
    quote
}

fn repair_attribute_quotes(text: &str) -> String {
    SINGLE_LINE_OPEN_TAG
        .replace_all(text, |caps: &regex::Captures<'_>| {
            let attrs = &caps[2];
            match unclosed_attr_quote(attrs) {
                Some(quote) => format!("<{}{}{}{}", &caps[1], attrs, quote, &caps[3]),
                None => caps[0].to_owned(),
            }
        })
        .into_owned()
}

fn repair_escaped_tags(text: &str) -> String {
    let after_backslash = BACKSLASH_TAG.replace_all(text, |caps: &regex::Captures<'_>| {
        if should_unescape_tag(&caps[2]) {
            format!("<{}{}>", &caps[1], &caps[2])
        } else {
            caps[0].to_owned()
        }
    });
    ENTITY_TAG
        .replace_all(&after_backslash, |caps: &regex::Captures<'_>| {
            if should_unescape_tag(&caps[2]) {
                format!("<{}{}>", &caps[1], &caps[2])
            } else {
                caps[0].to_owned()
            }
        })
        .into_owned()
}

fn count_straight_quotes(stripped: &str) -> usize {
    let mut count = 0;
    let mut prev = '\0';
    for ch in stripped.chars() {
        if ch == '"' && !prev.is_ascii_digit() {
            count += 1;
        }
        prev = ch;
    }
    count
}

fn repair_orphan_closing_quote(line: &str) -> String {
    let stripped = HTML_TAG.replace_all(line, "");
    if count_straight_quotes(&stripped).is_multiple_of(2) || stripped.contains('“') {
        return line.to_owned();
    }
    let prefix_len = LEADING_TAG.find(line).map_or(0, |m| m.end());
    let rest = &line[prefix_len..];
    if rest.trim_start_matches([' ', '\t']).starts_with(['"', '“']) {
        return line.to_owned();
    }
    if ORPHAN_QUOTE_BODY.is_match(rest).unwrap_or(false) {
        return format!("{}\"{}", &line[..prefix_len], rest);
    }
    line.to_owned()
}

fn repair_line_quotes(text: &str) -> String {
    text.split('\n')
        .map(|line| {
            if line.trim_start_matches([' ', '\t']).starts_with('|') {
                return line.to_owned();
            }
            let deduped = outside_regex(line, &HTML_TAG, |run| {
                DOUBLED_QUOTES.replace_all(run, r#"$1"$2""#).into_owned()
            });
            repair_orphan_closing_quote(&deduped)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn count_unescaped_single_stars(line: &str) -> usize {
    let no_tags = HTML_TAG.replace_all(line, "");
    let cleaned = no_tags.replace("\\*", "").replace("**", "");
    cleaned.bytes().filter(|&b| b == b'*').count()
}

fn repair_unclosed_leading_italic(line: &str) -> String {
    if line.trim_start_matches([' ', '\t']).starts_with('|') || BULLET_LINE.is_match(line) {
        return line.to_owned();
    }
    let trimmed = line.trim_start_matches([' ', '\t']);
    if !trimmed.starts_with('*') || trimmed.starts_with("**") || trimmed.starts_with("* ") {
        return line.to_owned();
    }
    if count_unescaped_single_stars(line).is_multiple_of(2) {
        return line.to_owned();
    }
    let Some(caps) = LEADING_UNCLOSED_ITALIC.captures(line) else {
        return line.to_owned();
    };
    let end = caps.get(0).map_or(0, |m| m.end());
    format!("{}*{}{}", &caps[1], &caps[2], &line[end..])
}

fn in_star_list(lines: &[&str], index: usize) -> bool {
    let current = lines.get(index).is_some_and(|l| STAR_BULLET.is_match(l));
    if !current {
        return false;
    }
    let prev = index > 0 && STAR_BULLET.is_match(lines[index - 1]);
    let next = lines
        .get(index + 1)
        .is_some_and(|l| STAR_BULLET.is_match(l));
    prev || next
}

fn repair_emphasis_run(run: &str, star_list: bool) -> String {
    let mut fixed = PADDED_BOLD.replace_all(run, "$1$2$3$4").into_owned();
    if !star_list {
        fixed = PADDED_ITALIC.replace_all(&fixed, "$1$2$3$4").into_owned();
    }
    fixed = MISMATCH_BOLD.replace_all(&fixed, "$1**$2**").into_owned();
    fixed = MISMATCH_ITALIC.replace_all(&fixed, "$1*$2*").into_owned();
    STUCK_ITALIC_PUNCT
        .replace_all(&fixed, "$1* $2")
        .into_owned()
}

fn repair_emphasis(text: &str) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    lines
        .iter()
        .enumerate()
        .map(|(index, &line)| {
            if line.trim_start_matches([' ', '\t']).starts_with('|') {
                return line.to_owned();
            }
            let star_list = in_star_list(&lines, index);
            let next = outside_regex(line, &HTML_TAG, |run| repair_emphasis_run(run, star_list));
            repair_unclosed_leading_italic(&next)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn unclosed_container_count(segments: &[Segment], open: &Regex, close: &Regex) -> usize {
    let mut opens = 0;
    let mut closes = 0;
    for segment in segments {
        let Segment::Prose(body) = segment else {
            continue;
        };
        let without_style = STYLE_BLOCK.replace_all(body, "");
        let visible = INLINE_CODE.replace_all(&without_style, "");
        opens += open.find_iter(&visible).count();
        closes += close.find_iter(&visible).count();
    }
    opens.saturating_sub(closes)
}

fn append_missing_containers(mut joined: String, segments: &[Segment], complete: bool) -> String {
    if !complete {
        return joined;
    }
    let details =
        unclosed_container_count(segments, &CONTAINER_DETAILS_OPEN, &CONTAINER_DETAILS_CLOSE);
    if details > 0 {
        joined.push('\n');
        joined.push_str(&"</details>".repeat(details));
    }
    let states =
        unclosed_container_count(segments, &CONTAINER_STATES_OPEN, &CONTAINER_STATES_CLOSE);
    if states > 0 {
        joined.push('\n');
        joined.push_str(&"</internal_states>".repeat(states));
    }
    joined
}

fn repair_prose_segment(segment: &str, complete: bool) -> String {
    let out = repair_unclosed_comment(segment, complete);
    let out = repair_unclosed_style(&out, complete);
    outside_regex(&out, &STYLE_BLOCK, |chunk| {
        let fixed = repair_unclosed_summary(chunk, complete);
        let fixed = outside_fancy(&fixed, &INLINE_CODE, |part| {
            let cleaned = repair_attribute_quotes(part);
            let cleaned = repair_escaped_tags(&cleaned);
            repair_line_quotes(&cleaned)
        });
        let fixed = repair_speech_tags(&fixed, complete);
        outside_fancy(&fixed, &INLINE_CODE, repair_emphasis)
    })
}
