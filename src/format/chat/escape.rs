use std::borrow::Cow;

/// Marks an escape that `serde_json` refuses. A code point equal to the mark is
/// stored twice, so that a mark is always the start of a marked escape.
const MARK: char = '\u{10FFFF}';
/// A marked surrogate is stored as the mark and this base plus the surrogate's
/// distance from [`FIRST_SURROGATE`], which lands in Private Use Area-A.
const MARKED_SURROGATE: u32 = 0xF_0000;
const FIRST_SURROGATE: u32 = 0xD800;
const FIRST_LOW_SURROGATE: u32 = 0xDC00;
const LAST_SURROGATE: u32 = 0xDFFF;
/// The length of `\uXXXX` in characters.
const ESCAPE_WIDTH: usize = 6;

/// The code point of the `\uXXXX` escape at `at`.
fn escape_at(text: &[char], at: usize) -> Option<u32> {
    if text.get(at) != Some(&'\\') || text.get(at + 1) != Some(&'u') {
        return None;
    }
    let digits = text.get(at + 2..at + ESCAPE_WIDTH)?;
    if !digits.iter().all(char::is_ascii_hexdigit) {
        return None;
    }
    u32::from_str_radix(&digits.iter().collect::<String>(), 16).ok()
}

/// The code point of the valid surrogate pair escaped at `at`.
fn pair_at(text: &[char], at: usize) -> Option<u32> {
    let high =
        escape_at(text, at).filter(|code| (FIRST_SURROGATE..FIRST_LOW_SURROGATE).contains(code))?;
    let low = escape_at(text, at + ESCAPE_WIDTH)
        .filter(|code| (FIRST_LOW_SURROGATE..=LAST_SURROGATE).contains(code))?;
    Some(0x1_0000 + ((high - FIRST_SURROGATE) << 10) + (low - FIRST_LOW_SURROGATE))
}

/// Marks what starts at `at` and answers how many characters it read.
fn mark_at(text: &[char], at: usize, marked: &mut String) -> usize {
    if let Some(pair) = pair_at(text, at) {
        if pair == MARK as u32 {
            marked.extend([MARK, MARK]);
        } else {
            marked.extend(&text[at..at + 2 * ESCAPE_WIDTH]);
        }
        return 2 * ESCAPE_WIDTH;
    }
    let lone = escape_at(text, at).filter(|code| (FIRST_SURROGATE..=LAST_SURROGATE).contains(code));
    if let Some(held) =
        lone.and_then(|code| char::from_u32(MARKED_SURROGATE + code - FIRST_SURROGATE))
    {
        marked.extend([MARK, held]);
        return ESCAPE_WIDTH;
    }
    let Some(&character) = text.get(at) else {
        return 1;
    };
    marked.push(character);
    if character == MARK {
        marked.push(MARK);
        return 1;
    }
    match text.get(at + 1) {
        Some(&escaped) if character == '\\' => {
            marked.push(escaped);
            2
        }
        _ => 1,
    }
}

/// Rewrites the escapes `serde_json` refuses but `JSON.parse` keeps, so that
/// `serde_json` reads the line. Chats SillyTavern wrote hold a lone surrogate
/// escape such as `\ud83d`, which is not a character.
pub(crate) fn mark(line: &str) -> Cow<'_, str> {
    if !line.contains("\\u") && !line.contains(MARK) {
        return Cow::Borrowed(line);
    }
    let text: Vec<char> = line.chars().collect();
    let mut marked = String::with_capacity(line.len());
    let mut at = 0;
    while at < text.len() {
        at += mark_at(&text, at, &mut marked);
    }
    Cow::Owned(marked)
}

/// The surrogate that a marked character holds.
fn surrogate_of(held: char) -> Option<u32> {
    let distance = (held as u32).checked_sub(MARKED_SURROGATE)?;
    let code = FIRST_SURROGATE + distance;
    (code <= LAST_SURROGATE).then_some(code)
}

/// Unmarks what starts at `at` and answers how many characters it read.
fn unmark_at(marked: &[char], at: usize, line: &mut String) -> usize {
    if let Some(&[MARK, held]) = marked.get(at..at + 2) {
        if held == MARK {
            line.push(MARK);
            return 2;
        }
        if let Some(code) = surrogate_of(held) {
            line.push_str(&format!("\\u{code:04x}"));
            return 2;
        }
    }
    if let Some(&character) = marked.get(at) {
        line.push(character);
    }
    1
}

/// Writes marked escapes the way SillyTavern's `JSON.stringify` writes them: a
/// lone surrogate as a lowercase `\uXXXX`, every other character as itself.
pub(crate) fn unmark(text: &str) -> Cow<'_, str> {
    if !text.contains(MARK) {
        return Cow::Borrowed(text);
    }
    let marked: Vec<char> = text.chars().collect();
    let mut line = String::with_capacity(text.len());
    let mut at = 0;
    while at < marked.len() {
        at += unmark_at(&marked, at, &mut line);
    }
    Cow::Owned(line)
}

/// Text a chat holds, for a reader that takes characters rather than JSON: a
/// lone surrogate becomes U+FFFD, which is what Node's UTF-8 encoder writes
/// for one when SillyTavern exports a chat as text.
#[must_use]
pub fn readable(text: &str) -> String {
    let marked: Vec<char> = text.chars().collect();
    let mut plain = String::with_capacity(text.len());
    let mut at = 0;
    while at < marked.len() {
        match marked.get(at..at + 2) {
            Some(&[MARK, MARK]) => plain.push(MARK),
            Some(&[MARK, held]) if surrogate_of(held).is_some() => plain.push('\u{FFFD}'),
            _ => {
                plain.push(marked[at]);
                at += 1;
                continue;
            }
        }
        at += 2;
    }
    plain
}
