//! Cutting a message or a file into the chunks that are embedded one by one,
//! as SillyTavern's `splitRecursive` in `public/scripts/utils.js` and
//! `vectorizeFile`, `overlapChunks` and `splitByChunks` in
//! `public/scripts/extensions/vectors/index.js` do
//! (<https://github.com/SillyTavern/SillyTavern/tree/release/public/scripts>).
//!
//! Lengths count characters, where JavaScript counts UTF-16 code units, so a
//! text past the Basic Multilingual Plane makes a little longer chunks here.

use std::borrow::Cow;
use std::sync::LazyLock;

use regex::Regex;

/// The boundaries a text is cut at, best first: paragraphs, lines, words and
/// at last any character. A delimiter the settings force goes ahead of them.
pub fn delimiters(forced: &str) -> Vec<&str> {
    let mut out = vec!["\n\n", "\n", " ", ""];
    if !forced.is_empty() {
        out.insert(0, forced);
    }
    out
}

/// `splitRecursive`: `input` cut at the first of `delimiters` that splits it
/// into parts under `length` characters, each part that is still too long cut
/// at the next delimiter, and then neighbours joined back together while they
/// fit. A `length` of zero keeps the text whole.
///
/// ```
/// use taverne::prompt::injection::vectors::chunks::{delimiters, split};
///
/// let chunks = split("one two\n\nthree four", 10, &delimiters(""));
/// assert_eq!(chunks, ["one two", "three four"]);
/// ```
pub fn split(input: &str, length: usize, delimiters: &[&str]) -> Vec<String> {
    if length == 0 {
        return vec![input.to_owned()];
    }
    let delimiter = delimiters.first().copied().unwrap_or("");
    if delimiter.is_empty() {
        let letters = input
            .char_indices()
            .map(|(at, letter)| (&input[at..at + letter.len_utf8()], 1));
        return merge(letters, length, delimiter);
    }
    let rest = delimiters.get(1..).unwrap_or_default();
    let mut flat: Vec<(Cow<'_, str>, usize)> = Vec::new();
    for part in input.split(delimiter) {
        let count = chars(part);
        if count < length {
            flat.push((Cow::Borrowed(part), count));
        } else {
            flat.extend(split(part, length, rest).into_iter().map(|piece| {
                let count = chars(&piece);
                (Cow::Owned(piece), count)
            }));
        }
    }
    merge(flat, length, delimiter)
}

/// Joins neighbouring parts, each with its length in characters, with
/// `delimiter` while the joined chunk stays within `length`.
fn merge<S: AsRef<str> + Into<String>>(
    parts: impl IntoIterator<Item = (S, usize)>,
    length: usize,
    delimiter: &str,
) -> Vec<String> {
    let gap = chars(delimiter);
    let mut out: Vec<String> = Vec::new();
    let mut parts = parts.into_iter().peekable();
    while let Some((first, mut count)) = parts.next() {
        let mut chunk: String = first.into();
        while let Some((next, more)) = parts.peek() {
            if count + more + gap > length {
                break;
            }
            chunk.push_str(delimiter);
            chunk.push_str(next.as_ref());
            count += more + gap;
            parts.next();
        }
        out.push(chunk);
    }
    out
}

/// How a file is cut.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cut<'a> {
    /// The chunk length in characters, or zero to keep the file whole.
    pub size: usize,
    /// How much of each neighbour a chunk takes in, in percent of `size`.
    pub overlap_percent: usize,
    /// `force_chunk_delimiter`.
    pub forced: &'a str,
    /// `only_custom_boundary`: cut at the forced delimiter and nowhere else.
    pub only_forced: bool,
}

/// `vectorizeFile`: the chunks of a file's text. With an overlap, each chunk
/// is cut that much shorter and then takes in half of it from the end of the
/// chunk before and half from the start of the chunk after.
pub fn file(text: &str, cut: Cut<'_>) -> Vec<String> {
    let overlap = (cut.size * cut.overlap_percent + 50) / 100;
    let chunks: Vec<String> = if cut.only_forced && !cut.forced.is_empty() {
        text.split(cut.forced).map(str::to_owned).collect()
    } else {
        split(
            text,
            cut.size - overlap.min(cut.size),
            &delimiters(cut.forced),
        )
    };
    if overlap == 0 {
        return chunks;
    }
    let half = overlap / 2;
    (0..chunks.len())
        .map(|at| {
            let before = at
                .checked_sub(1)
                .map(|previous| from_sentence_start(&tail(&chunks[previous], half)))
                .unwrap_or_default();
            let after = chunks
                .get(at + 1)
                .map(|next| to_sentence_end(&head(next, half)))
                .unwrap_or_default();
            [before, chunks[at].clone(), after]
                .into_iter()
                .filter(|piece| !piece.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect()
}

/// Marks that end a sentence for [`to_sentence_end`], `trimToEndSentence`'s
/// list in `public/scripts/utils.js`.
const ENDINGS: [char; 19] = [
    '.', '!', '?', '*', '"', ')', '}', '`', ']', '$', '。', '！', '？', '”', '）', '】', '’', '」',
    '_',
];

static EMOJI: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\p{Emoji_Presentation}|\p{Extended_Pictographic}").expect("the pattern is valid")
});

/// `trimToEndSentence`: `text` cut after its last sentence mark or emoji,
/// and before the space ahead of a mark that follows one. Text with neither
/// keeps all but its trailing whitespace.
fn to_sentence_end(text: &str) -> String {
    let characters: Vec<char> = text.chars().collect();
    let mut buffer = [0u8; 4];
    let last = (0..characters.len()).rev().find_map(|at| {
        let character = characters[at];
        let emoji = EMOJI.is_match(character.encode_utf8(&mut buffer));
        if !ENDINGS.contains(&character) && !emoji {
            return None;
        }
        let spaced = at > 0 && characters[at - 1].is_whitespace();
        Some(if !emoji && spaced { at - 1 } else { at })
    });
    match last {
        Some(at) => characters[..=at]
            .iter()
            .collect::<String>()
            .trim_end()
            .to_owned(),
        None => text.trim_end().to_owned(),
    }
}

/// `trimToStartSentence`: `text` from after the first sentence it cuts into,
/// which is where its first `.`, or an earlier `!`, `?` or line break, ends.
/// A mark is skipped with the character after it, a line break alone. Text
/// with no `.` past its start stays whole, as there.
fn from_sentence_start(text: &str) -> String {
    let characters: Vec<char> = text.chars().collect();
    let find = |mark: char| characters.iter().position(|found| *found == mark);
    let Some(mut first) = find('.') else {
        return text.to_owned();
    };
    let mut line = false;
    for (mark, is_line) in [('!', false), ('?', false), ('\n', true)] {
        if let Some(at) = find(mark).filter(|at| *at > 0 && *at < first) {
            first = at;
            line = is_line;
        }
    }
    if first == 0 {
        return text.to_owned();
    }
    let skip = if line { first + 1 } else { first + 2 };
    characters.iter().skip(skip).collect()
}

/// `splitByChunks`: a message cut into chunks of `size` characters, or kept
/// whole when `size` is zero.
pub fn message(text: &str, size: usize, forced: &str) -> Vec<String> {
    if size == 0 {
        return vec![text.to_owned()];
    }
    split(text, size, &delimiters(forced))
}

fn chars(text: &str) -> usize {
    text.chars().count()
}

fn head(text: &str, count: usize) -> String {
    text.chars().take(count).collect()
}

fn tail(text: &str, count: usize) -> String {
    let skip = chars(text).saturating_sub(count);
    text.chars().skip(skip).collect()
}
