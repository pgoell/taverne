//! Cutting a message or a file into the chunks that are embedded one by one,
//! as SillyTavern's `splitRecursive` in `public/scripts/utils.js` and
//! `vectorizeFile`, `overlapChunks` and `splitByChunks` in
//! `public/scripts/extensions/vectors/index.js` do
//! (<https://github.com/SillyTavern/SillyTavern/tree/release/public/scripts>).
//!
//! Lengths count characters, where JavaScript counts UTF-16 code units, so a
//! text past the Basic Multilingual Plane makes a little longer chunks here.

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
    let rest = delimiters.get(1..).unwrap_or_default();
    let parts: Vec<String> = if delimiter.is_empty() {
        input.chars().map(String::from).collect()
    } else {
        input.split(delimiter).map(str::to_owned).collect()
    };
    let flat: Vec<String> = parts
        .into_iter()
        .flat_map(|part| {
            if chars(&part) < length || delimiter.is_empty() {
                vec![part]
            } else {
                split(&part, length, rest)
            }
        })
        .collect();
    merge(flat, length, delimiter)
}

/// Joins neighbouring parts with `delimiter` while the joined chunk stays
/// within `length`.
fn merge(parts: Vec<String>, length: usize, delimiter: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut parts = parts.into_iter().peekable();
    while let Some(mut chunk) = parts.next() {
        while let Some(next) = parts.peek() {
            if chars(&chunk) + chars(next) + chars(delimiter) > length {
                break;
            }
            chunk.push_str(delimiter);
            chunk.push_str(next);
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
    if cut.only_forced && !cut.forced.is_empty() {
        return text.split(cut.forced).map(str::to_owned).collect();
    }
    let overlap = (cut.size * cut.overlap_percent + 50) / 100;
    let size = if overlap > 0 {
        cut.size - overlap.min(cut.size)
    } else {
        cut.size
    };
    let chunks = split(text, size, &delimiters(cut.forced));
    if overlap == 0 {
        return chunks;
    }
    let half = overlap / 2;
    (0..chunks.len())
        .map(|at| {
            let before = at
                .checked_sub(1)
                .map(|previous| tail(&chunks[previous], half))
                .unwrap_or_default();
            let after = chunks
                .get(at + 1)
                .map(|next| head(next, half))
                .unwrap_or_default();
            [before, chunks[at].clone(), after]
                .into_iter()
                .filter(|piece| !piece.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect()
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
