//! Repairs unclosed, repeated, mismatched, spaced, truncated, or orphan
//! colour and `<font color>` speech tags paragraph by paragraph.

use std::sync::LazyLock;

use fancy_regex::Regex as FancyRegex;
use regex::Regex;

/// CSS named colours (<https://www.w3.org/TR/css-color-4/#named-colors>) used
/// as custom dialogue tags (`<salmon>`, `<orange:shout>`).
const NAMED_COLOURS: &[&str] = &[
    "aliceblue",
    "antiquewhite",
    "aqua",
    "aquamarine",
    "azure",
    "beige",
    "bisque",
    "black",
    "blanchedalmond",
    "blue",
    "blueviolet",
    "brown",
    "burlywood",
    "cadetblue",
    "chartreuse",
    "chocolate",
    "coral",
    "cornflowerblue",
    "cornsilk",
    "crimson",
    "cyan",
    "darkblue",
    "darkcyan",
    "darkgoldenrod",
    "darkgray",
    "darkgreen",
    "darkgrey",
    "darkkhaki",
    "darkmagenta",
    "darkolivegreen",
    "darkorange",
    "darkorchid",
    "darkred",
    "darksalmon",
    "darkseagreen",
    "darkslateblue",
    "darkslategray",
    "darkslategrey",
    "darkturquoise",
    "darkviolet",
    "deeppink",
    "deepskyblue",
    "dimgray",
    "dimgrey",
    "dodgerblue",
    "firebrick",
    "floralwhite",
    "forestgreen",
    "fuchsia",
    "gainsboro",
    "ghostwhite",
    "gold",
    "goldenrod",
    "gray",
    "green",
    "greenyellow",
    "grey",
    "honeydew",
    "hotpink",
    "indianred",
    "indigo",
    "ivory",
    "khaki",
    "lavender",
    "lavenderblush",
    "lawngreen",
    "lemonchiffon",
    "lightblue",
    "lightcoral",
    "lightcyan",
    "lightgoldenrodyellow",
    "lightgray",
    "lightgreen",
    "lightgrey",
    "lightpink",
    "lightsalmon",
    "lightseagreen",
    "lightskyblue",
    "lightslategray",
    "lightslategrey",
    "lightsteelblue",
    "lightyellow",
    "lime",
    "limegreen",
    "linen",
    "magenta",
    "maroon",
    "mediumaquamarine",
    "mediumblue",
    "mediumorchid",
    "mediumpurple",
    "mediumseagreen",
    "mediumslateblue",
    "mediumspringgreen",
    "mediumturquoise",
    "mediumvioletred",
    "midnightblue",
    "mintcream",
    "mistyrose",
    "moccasin",
    "navajowhite",
    "navy",
    "oldlace",
    "olive",
    "olivedrab",
    "orange",
    "orangered",
    "orchid",
    "palegoldenrod",
    "palegreen",
    "paleturquoise",
    "palevioletred",
    "papayawhip",
    "peachpuff",
    "peru",
    "pink",
    "plum",
    "powderblue",
    "purple",
    "rebeccapurple",
    "red",
    "rosybrown",
    "royalblue",
    "saddlebrown",
    "salmon",
    "sandybrown",
    "seagreen",
    "seashell",
    "sienna",
    "silver",
    "skyblue",
    "slateblue",
    "slategray",
    "slategrey",
    "snow",
    "springgreen",
    "steelblue",
    "tan",
    "teal",
    "thistle",
    "tomato",
    "turquoise",
    "violet",
    "wheat",
    "white",
    "whitesmoke",
    "yellow",
    "yellowgreen",
];

static SPACED_COLOUR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"<(/?)[ \t]*([A-Za-z]+)(?:[ \t]*:[ \t]*([A-Za-z][\w-]*))?[ \t]*>").expect("valid")
});
static TRUNCATED_COLOUR_CLOSE: LazyLock<FancyRegex> = LazyLock::new(|| {
    FancyRegex::new(r"</([A-Za-z]+(?::[A-Za-z][\w-]*)?)(?=[ \t]|$|\n)").expect("valid")
});
static SPEECH_TOKEN: LazyLock<FancyRegex> = LazyLock::new(|| {
    FancyRegex::new(
        r"(?i)((`+)[^`\n]+?\2)|<(font)\b[^>]*\bcolor\s*=[^>]*>|(</font\s*>)|(</>)|<(/?)([A-Za-z]+(?::[A-Za-z][\w-]*)?)>|(<[^>]+>)",
    )
    .expect("valid")
});
static PARAGRAPH_SPLIT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\n[ \t]*\n+").expect("valid"));

/// Whether `name` (or its base before `:`) is a CSS named colour used for speech tags.
pub(super) fn is_colour_tag(name: &str) -> bool {
    let base = name.split(':').next().unwrap_or("").to_ascii_lowercase();
    NAMED_COLOURS.binary_search(&base.as_str()).is_ok()
}

/// Repairs colour and inline `<font color>` speech tags across every paragraph of `text`.
/// When `complete` is false, a colour tag still open at the end of the final paragraph is left open.
pub(super) fn repair_speech_tags(text: &str, complete: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    for sep in PARAGRAPH_SPLIT.find_iter(text) {
        out.push_str(&repair_paragraph_speech(
            &text[cursor..sep.start()],
            complete,
            false,
        ));
        out.push_str(sep.as_str());
        cursor = sep.end();
    }
    out.push_str(&repair_paragraph_speech(&text[cursor..], complete, true));
    out
}

fn normalize_colour_tag_syntax(text: &str, complete: bool, is_last: bool) -> String {
    let tightened = SPACED_COLOUR
        .replace_all(text, |caps: &regex::Captures<'_>| {
            if !is_colour_tag(&caps[2]) {
                return caps[0].to_owned();
            }
            match caps.get(3) {
                Some(variant) => format!("<{}{}:{}>", &caps[1], &caps[2], variant.as_str()),
                None => format!("<{}{}>", &caps[1], &caps[2]),
            }
        })
        .into_owned();
    let mut out = String::with_capacity(tightened.len());
    let mut cursor = 0;
    for caps in TRUNCATED_COLOUR_CLOSE
        .captures_iter(tightened.as_str())
        .flatten()
    {
        let (Some(whole), Some(full)) = (caps.get(0), caps.get(1)) else {
            continue;
        };
        out.push_str(&tightened[cursor..whole.start()]);
        let at_eof = whole.end() == tightened.len();
        if is_colour_tag(full.as_str()) && (complete || !is_last || !at_eof) {
            out.push_str("</");
            out.push_str(full.as_str());
            out.push('>');
        } else {
            out.push_str(whole.as_str());
        }
        cursor = whole.end();
    }
    out.push_str(&tightened[cursor..]);
    out
}

enum SpeechToken {
    Code(String),
    Open {
        raw: String,
        base: String,
        close: String,
        font: bool,
    },
    Close {
        raw: String,
        full: String,
        font: bool,
        shorthand: bool,
    },
    Tag(String),
    Text(String),
}

impl SpeechToken {
    fn raw(&self) -> &str {
        match self {
            Self::Code(s) | Self::Tag(s) | Self::Text(s) => s,
            Self::Open { raw, .. } | Self::Close { raw, .. } => raw,
        }
    }
}

fn classify_speech_capture(caps: &fancy_regex::Captures<'_, str>) -> SpeechToken {
    let raw = caps.get(0).map_or("", |m| m.as_str()).to_owned();
    if caps.get(1).is_some() {
        return SpeechToken::Code(raw);
    }
    if caps.get(3).is_some() {
        return SpeechToken::Open {
            raw,
            base: "font".to_owned(),
            close: "</font>".to_owned(),
            font: true,
        };
    }
    if caps.get(4).is_some() {
        return SpeechToken::Close {
            raw,
            full: "font".to_owned(),
            font: true,
            shorthand: false,
        };
    }
    if caps.get(5).is_some() {
        return SpeechToken::Close {
            raw,
            full: String::new(),
            font: false,
            shorthand: true,
        };
    }
    if let Some(colour_name) = caps.get(7).map(|m| m.as_str())
        && is_colour_tag(colour_name)
    {
        let lower = colour_name.to_ascii_lowercase();
        let base = lower.split(':').next().unwrap_or(&lower).to_owned();
        if caps.get(6).map(|m| m.as_str()) == Some("/") {
            return SpeechToken::Close {
                raw,
                full: lower,
                font: false,
                shorthand: false,
            };
        }
        return SpeechToken::Open {
            raw,
            base,
            close: format!("</{colour_name}>"),
            font: false,
        };
    }
    if caps.get(8).is_some() {
        return SpeechToken::Tag(raw);
    }
    SpeechToken::Text(raw)
}

fn tokenize_speech(paragraph: &str) -> Vec<SpeechToken> {
    let mut tokens = Vec::new();
    let mut cursor = 0;
    for caps in SPEECH_TOKEN.captures_iter(paragraph).flatten() {
        let Some(whole) = caps.get(0) else { continue };
        if whole.start() > cursor {
            tokens.push(SpeechToken::Text(
                paragraph[cursor..whole.start()].to_owned(),
            ));
        }
        tokens.push(classify_speech_capture(&caps));
        cursor = whole.end();
    }
    if cursor < paragraph.len() {
        tokens.push(SpeechToken::Text(paragraph[cursor..].to_owned()));
    }
    tokens
}

struct OpenSpeech {
    base: String,
    close: String,
    font: bool,
    has_content: bool,
    in_quote: bool,
    quote_opened: bool,
    quote_close_at: Option<usize>,
}

fn closer_ahead_before_opener(tokens: &[SpeechToken], from: usize, font: bool) -> bool {
    for token in &tokens[from..] {
        match token {
            SpeechToken::Open { .. } => return false,
            SpeechToken::Close {
                font: close_font,
                shorthand,
                ..
            } => {
                return if font {
                    *close_font
                } else {
                    !*close_font || *shorthand
                };
            }
            SpeechToken::Code(_) | SpeechToken::Tag(_) | SpeechToken::Text(_) => {}
        }
    }
    false
}

fn has_trailing_content(tokens: &[SpeechToken], index: usize, rest: &str, open_base: &str) -> bool {
    if !rest.trim().is_empty() {
        return true;
    }
    for token in &tokens[index + 1..] {
        match token {
            SpeechToken::Close { .. } => return false,
            SpeechToken::Open { base, .. } if base == open_base => return false,
            other if !other.raw().trim().is_empty() => return true,
            _ => {}
        }
    }
    false
}

fn wrap_preceding_quote(out: &str, open_tag: &str, close_tag: &str) -> Option<String> {
    let body = out.trim_end_matches([' ', '\t']);
    let trailing = &out[body.len()..];
    let last = body.chars().last()?;
    if last != '"' && last != '”' {
        return None;
    }
    let opener = if last == '”' { '“' } else { '"' };
    let search = &body[..body.len() - last.len_utf8()];
    let at = find_quote_opener(search, opener)?;
    Some(format!(
        "{}{}{}{}{}",
        &body[..at],
        open_tag,
        &body[at..],
        trailing,
        close_tag
    ))
}

fn find_quote_opener(search: &str, opener: char) -> Option<usize> {
    for (idx, ch) in search.char_indices().rev() {
        if ch == '>' {
            break;
        }
        if ch == opener {
            let after_digit = opener == '"'
                && search[..idx]
                    .chars()
                    .next_back()
                    .is_some_and(|prev| prev.is_ascii_digit());
            if !after_digit {
                return Some(idx);
            }
        }
    }
    None
}

fn close_open_speech(out: &mut String, open: &mut Option<OpenSpeech>) {
    let Some(held) = open.take() else { return };
    if let Some(at) = held.quote_close_at {
        out.insert_str(at, &held.close);
    } else {
        out.push_str(&held.close);
    }
}

fn consume_speech_text(
    text: &str,
    tokens: &[SpeechToken],
    index: usize,
    out: &mut String,
    open: &mut Option<OpenSpeech>,
) {
    let Some(state) = open.as_mut() else {
        out.push_str(text);
        return;
    };
    let mut prev = out.chars().next_back().unwrap_or('\0');
    for (byte_at, ch) in text.char_indices() {
        if !ch.is_whitespace() {
            state.has_content = true;
        }
        out.push(ch);
        let opened = ch == '“' || (ch == '"' && !state.in_quote && !prev.is_ascii_digit());
        let closed = ch == '”' || (ch == '"' && state.in_quote);
        if !state.quote_opened && opened {
            state.in_quote = true;
            state.quote_opened = true;
        } else if state.in_quote && closed {
            state.in_quote = false;
            state.quote_close_at = Some(out.len());
            let rest = &text[byte_at + ch.len_utf8()..];
            if !closer_ahead_before_opener(tokens, index + 1, state.font)
                && has_trailing_content(tokens, index, rest, &state.base)
            {
                out.push_str(&state.close);
                *open = None;
                out.push_str(rest);
                return;
            }
        }
        prev = ch;
    }
}

fn handle_speech_open(
    raw: &str,
    base: &str,
    close: &str,
    font: bool,
    out: &mut String,
    open: &mut Option<OpenSpeech>,
) {
    if let Some(held) = open.as_ref() {
        if held.base == base && held.has_content {
            out.push_str(&held.close);
            *open = None;
            return;
        }
        close_open_speech(out, open);
    }
    *open = Some(OpenSpeech {
        base: base.to_owned(),
        close: close.to_owned(),
        font,
        has_content: false,
        in_quote: false,
        quote_opened: false,
        quote_close_at: None,
    });
    out.push_str(raw);
}

fn handle_speech_close(
    raw: &str,
    full: &str,
    font: bool,
    shorthand: bool,
    out: &mut String,
    open: &mut Option<OpenSpeech>,
) {
    if let Some(held) = open.as_ref() {
        let matches = if held.font { font } else { !font || shorthand };
        if matches {
            out.push_str(&held.close);
            *open = None;
            return;
        }
    }
    if !shorthand && !font {
        let opener = format!("<{full}>");
        if let Some(wrapped) = wrap_preceding_quote(out, &opener, raw) {
            *out = wrapped;
            return;
        }
    }
    out.push_str(raw);
}

fn repair_paragraph_speech(paragraph: &str, complete: bool, is_last: bool) -> String {
    let normalized = normalize_colour_tag_syntax(paragraph, complete, is_last);
    let tokens = tokenize_speech(&normalized);
    let mut out = String::with_capacity(normalized.len());
    let mut open: Option<OpenSpeech> = None;
    for (index, token) in tokens.iter().enumerate() {
        match token {
            SpeechToken::Code(raw) | SpeechToken::Tag(raw) => {
                if let Some(held) = open.as_mut() {
                    held.has_content = true;
                }
                out.push_str(raw);
            }
            SpeechToken::Open {
                raw,
                base,
                close,
                font,
            } => handle_speech_open(raw, base, close, *font, &mut out, &mut open),
            SpeechToken::Close {
                raw,
                full,
                font,
                shorthand,
            } => handle_speech_close(raw, full, *font, *shorthand, &mut out, &mut open),
            SpeechToken::Text(text) => {
                consume_speech_text(text, &tokens, index, &mut out, &mut open);
            }
        }
    }
    if complete || !is_last {
        close_open_speech(&mut out, &mut open);
    }
    out
}
