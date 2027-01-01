use std::sync::Arc;

use super::Flags;

/// A delimiter the grammar tests for, anchored at one position.
#[derive(Clone, Copy, Debug)]
pub(super) enum Symbol {
    /// Literal chars, such as `{:` or `|`.
    Text(&'static str),
    /// One whitespace char.
    Space,
    /// `//` or `/#`, which start a comment.
    Comment,
    /// `/breakpoint` and, after optional whitespace, the `|` SillyTavern requires.
    BreakPoint,
    /// `/break` followed by whitespace, a `|`, or the end of the text.
    Break,
}

impl Symbol {
    fn matches(self, chars: &[char], at: usize) -> bool {
        let rest = chars.get(at..).unwrap_or_default();
        match self {
            Self::Text(text) => {
                let mut ahead = rest.iter();
                text.chars().all(|char| ahead.next() == Some(&char))
            }
            Self::Space => rest.first().is_some_and(|char| char.is_whitespace()),
            Self::Comment => rest.first() == Some(&'/') && matches!(rest.get(1), Some('/' | '#')),
            Self::BreakPoint => {
                Self::Text("/breakpoint").matches(chars, at) && {
                    let after = &rest["/breakpoint".len()..];
                    let spaces = after.iter().take_while(|char| char.is_whitespace()).count();
                    after.get(spaces) == Some(&'|')
                }
            }
            Self::Break => {
                Self::Text("/break").matches(chars, at) && {
                    match rest.get("/break".len()) {
                        None => true,
                        Some(&char) => char == '|' || char.is_whitespace(),
                    }
                }
            }
        }
    }
}

/// Where the reader stands in the text, and the escape state that goes with it.
///
/// `take` and `test_symbol` are SillyTavern's own: a test that finds the symbol
/// behind backslashes steps over one backslash and reports that the symbol is not
/// there, so the caller takes the escaped char as part of a value. Everything the
/// grammar knows about backslashes lives here.
pub(super) struct Cursor {
    chars: Arc<[char]>,
    /// Where the whitespace the text ends with begins.
    trailing: usize,
    index: usize,
    jumped: bool,
    flags: Flags,
}

enum Probe {
    Absent,
    Present { escapes: usize },
}

impl Cursor {
    pub(super) fn new(text: &str, flags: Flags) -> Self {
        let chars: Arc<[char]> = text.chars().collect();
        let trailing = chars
            .iter()
            .rposition(|char| !char.is_whitespace())
            .map_or(0, |last| last + 1);
        Self {
            chars,
            trailing,
            index: 0,
            jumped: false,
            flags,
        }
    }

    pub(super) fn chars(&self) -> &[char] {
        &self.chars
    }

    /// The text, to be shared with the closures read from it.
    pub(super) fn source(&self) -> Arc<[char]> {
        Arc::clone(&self.chars)
    }

    pub(super) fn index(&self) -> usize {
        self.index
    }

    pub(super) fn char(&self) -> Option<char> {
        self.chars.get(self.index).copied()
    }

    pub(super) fn flags(&self) -> Flags {
        self.flags
    }

    pub(super) fn set_flags(&mut self, flags: Flags) {
        self.flags = flags;
    }

    /// Whether a backslash was stepped over and its escaped char is still untaken.
    pub(super) fn jumped(&self) -> bool {
        self.jumped
    }

    pub(super) fn at_end(&self) -> bool {
        self.index >= self.chars.len()
    }

    /// SillyTavern's `endOfText`: past the last char, or on whitespace with nothing
    /// but whitespace left. A single trailing whitespace char does not count.
    pub(super) fn end_of_text(&self) -> bool {
        self.at_end() || (self.index >= self.trailing && self.index + 1 < self.chars.len())
    }

    pub(super) fn take(&mut self) -> Option<char> {
        self.jumped = false;
        let char = self.char();
        self.index += 1;
        char
    }

    pub(super) fn take_n(&mut self, count: usize) {
        for _ in 0..count {
            self.take();
        }
    }

    pub(super) fn discard_whitespace(&mut self) {
        while self.char().is_some_and(char::is_whitespace) {
            self.take();
        }
    }

    /// Whether the symbol stands here unescaped. When it stands here behind
    /// backslashes, steps over one backslash and answers `false`.
    pub(super) fn test_symbol(&mut self, symbol: Symbol) -> bool {
        match self.probe(0, symbol) {
            Probe::Absent => false,
            Probe::Present { escapes: 0 } => true,
            Probe::Present { .. } => {
                if !self.jumped {
                    self.index += 1;
                    self.jumped = true;
                }
                false
            }
        }
    }

    /// Whether the symbol stands unescaped `offset` chars ahead, without moving.
    pub(super) fn peek_symbol(&self, offset: usize, symbol: Symbol) -> bool {
        matches!(self.probe(offset, symbol), Probe::Present { escapes: 0 })
    }

    fn probe(&self, offset: usize, symbol: Symbol) -> Probe {
        let at = (self.index + offset).saturating_sub(usize::from(self.jumped));
        let escapes = if self.flags.strict_escaping {
            self.chars[at.min(self.chars.len())..]
                .iter()
                .take_while(|&&char| char == '\\')
                .count()
        } else {
            usize::from(self.chars.get(at) == Some(&'\\'))
        };
        if symbol.matches(&self.chars, at + escapes) {
            Probe::Present { escapes }
        } else {
            Probe::Absent
        }
    }
}
