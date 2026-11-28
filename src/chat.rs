use serde_json::Value;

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

fn is_falsy(line: &Value) -> bool {
    match line {
        Value::Null => true,
        Value::Bool(flag) => !flag,
        Value::Number(number) => number.as_f64() == Some(0.0),
        Value::String(text) => text.is_empty(),
        Value::Array(_) | Value::Object(_) => false,
    }
}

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
fn mark_escapes(line: &str) -> String {
    let text: Vec<char> = line.chars().collect();
    let mut marked = String::with_capacity(line.len());
    let mut at = 0;
    while at < text.len() {
        at += mark_at(&text, at, &mut marked);
    }
    marked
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
fn unmark_escapes(text: &str) -> String {
    let marked: Vec<char> = text.chars().collect();
    let mut line = String::with_capacity(text.len());
    let mut at = 0;
    while at < marked.len() {
        at += unmark_at(&marked, at, &mut line);
    }
    line
}

/// Reads a `.jsonl` chat: the header line, then one message per line. As in
/// SillyTavern, a line that is not JSON, or is an empty value, is dropped. A
/// lone surrogate escape is kept, and [`render`] writes it back:
///
/// ```
/// let stored = r#"{"mes":"\ud83d"}"#;
/// assert_eq!(taverne::chat::render(&taverne::chat::parse(stored)), stored);
/// ```
pub fn parse(text: &str) -> Vec<Value> {
    text.split('\n')
        .filter_map(|line| serde_json::from_str(&mark_escapes(line)).ok())
        .filter(|line| !is_falsy(line))
        .collect()
}

/// Writes a chat as SillyTavern stores it: one line each, no trailing newline.
pub fn render(lines: &[Value]) -> String {
    lines
        .iter()
        .map(|line| unmark_escapes(&line.to_string()))
        .collect::<Vec<_>>()
        .join("\n")
}
