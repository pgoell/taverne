use thiserror::Error;

/// Why the text is not a script, and where reading it stopped.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
#[error("{problem} at line {line}, column {column}")]
pub struct Error {
    /// What went wrong.
    pub problem: Problem,
    /// Char offset where reading stopped.
    pub index: usize,
    /// Newlines before [`index`](Self::index), counted from 0, as SillyTavern counts them.
    pub line: usize,
    /// Chars since the last newline, counted from 0, as SillyTavern counts them.
    pub column: usize,
}

/// What stopped the parse.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum Problem {
    /// A `/name` the [`Shapes`](super::Shapes) lookup does not know.
    #[error("unknown command \"/{0}\"")]
    UnknownCommand(String),
    /// A `{:` with no `:}`.
    #[error("unclosed closure")]
    UnclosedClosure,
    /// A `/*` with no `*|`.
    #[error("unclosed block comment")]
    UnclosedBlockComment,
    /// A `//` or `/#` comment with no `|` to end it. SillyTavern needs one even at
    /// the end of a script.
    #[error("unclosed comment")]
    UnclosedComment,
    /// Text after a command's arguments that is neither `|` nor `:}`.
    #[error("unexpected end of command \"/{0}\"")]
    UnexpectedEndOfCommand(String),
    /// Whitespace where a split unnamed argument expected another part.
    #[error("unexpected end of unnamed argument")]
    UnexpectedEndOfUnnamedArgument,
    /// A `"` with no closing `"`, or, without `STRICT_ESCAPING`, a `|` inside one.
    #[error("unexpected end of quoted value")]
    UnexpectedEndOfQuotedValue,
    /// A `[` with no closing `]`.
    #[error("unexpected end of list value")]
    UnexpectedEndOfListValue,
    /// `/parser-flag` with no flag to set.
    #[error("missing parser flag")]
    MissingParserFlag,
    /// Closures or block comments nested deeper than the parser reads. SillyTavern
    /// has no limit here and overflows its stack instead.
    #[error("nested too deeply")]
    TooDeep,
    /// More macros than the parser keeps the places of.
    #[error("too many macros")]
    TooManyMacros,
}

impl Error {
    pub(super) fn at(problem: Problem, chars: &[char], index: usize) -> Self {
        let before = &chars[..index.min(chars.len())];
        let line = before.iter().filter(|&&char| char == '\n').count();
        let column = before
            .iter()
            .rev()
            .take_while(|&&char| char != '\n')
            .count();
        Self {
            problem,
            index,
            line,
            column,
        }
    }
}
