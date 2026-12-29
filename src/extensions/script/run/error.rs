use thiserror::Error;

/// Why a run stopped before its last command.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum Error {
    /// `/abort` ran, or the run's reader went away.
    #[error("{reason}")]
    Aborted {
        /// What `/abort` was given, or why the runtime stopped the run.
        reason: String,
        /// `/abort quiet=true`: the client is not to show the reason.
        quiet: bool,
    },
    /// A command refused what it was given.
    #[error("{problem}")]
    Refused {
        /// What the command said.
        problem: String,
        /// Which command said it and where it stands, filled in by the
        /// executor, so a command itself only has to say what went wrong.
        at: Option<Spot>,
    },
    /// Closures nested deeper than the runtime runs. SillyTavern has no limit
    /// and overflows its stack; a server runs scripts it did not write.
    #[error("nested too deeply")]
    TooDeep,
    /// The run executed more steps than its step budget allows.
    #[error("script exceeded the limit of {limit} steps")]
    StepLimitExceeded { limit: usize },
    /// The run spent more active time than its timeout allows.
    #[error("script timed out after {limit_ms} ms")]
    TimedOut { limit_ms: u64 },
    /// The script text could not be read. The message names the problem
    /// alone, since [`Error::position`] carries the place counted from 1.
    #[error("{}", .0.problem)]
    Unreadable(#[from] crate::extensions::script::parse::Error),
}

/// Where in the script a command stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spot {
    /// The command's name, without its `/`.
    pub command: String,
    /// Newlines before the command, counted from 0, as SillyTavern counts them.
    pub line: usize,
    /// Chars since the last newline, counted from 0.
    pub column: usize,
}

impl Error {
    /// What a command answers when it refuses its arguments. The executor adds
    /// the command's name and place.
    #[must_use]
    pub fn refused(problem: impl Into<String>) -> Self {
        Self::Refused {
            problem: problem.into(),
            at: None,
        }
    }

    /// Where the run stopped, for a failure that carries a place.
    #[must_use]
    pub fn spot(&self) -> Option<&Spot> {
        match self {
            Self::Refused { at, .. } => at.as_ref(),
            _ => None,
        }
    }

    /// The line and column the failure names, counted from 1 as an editor
    /// counts them.
    #[must_use]
    pub fn position(&self) -> Option<(usize, usize)> {
        match self {
            Self::Refused { at: Some(at), .. } => Some((at.line + 1, at.column + 1)),
            Self::Unreadable(error) => Some((error.line + 1, error.column + 1)),
            _ => None,
        }
    }

    /// The same failure with `spot` filled in, when it carries no place yet.
    pub(super) fn located(self, spot: impl FnOnce() -> Spot) -> Self {
        match self {
            Self::Refused { problem, at: None } => Self::Refused {
                problem,
                at: Some(spot()),
            },
            other => other,
        }
    }
}

/// The line and column of `index` in `text`, counted from 0 as SillyTavern
/// counts them.
pub(super) fn place(text: &str, index: usize) -> (usize, usize) {
    let before: String = text.chars().take(index).collect();
    let line = before.matches('\n').count();
    let column = before
        .chars()
        .rev()
        .take_while(|&char| char != '\n')
        .count();
    (line, column)
}
