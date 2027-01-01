use core::ops::Range;
use std::sync::Arc;

/// Parser flags, set before the parse and changed by `/parser-flag` while it runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flags {
    /// `STRICT_ESCAPING`: a backslash escapes every delimiter and another backslash,
    /// and a quoted value runs to its closing quote even across a `|`.
    pub strict_escaping: bool,
    /// `REPLACE_GETVAR`: rewrite `{{getvar::}}` and `{{getglobalvar::}}` into scoped
    /// variables. SillyTavern 1.19.0 ships its macro engine on by default, which makes
    /// the rewrite a no-op, so this parser only records the flag.
    pub replace_getvar: bool,
}

/// A closure: the executors between `{:` and `:}`, or a whole script.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Closure {
    /// The closure's own parameters, `{: a=1 b= :}`.
    pub arguments: Vec<NamedArg>,
    /// What the closure runs, in order.
    pub executors: Vec<Command>,
    /// Whether the closure is written `{: … :}()`, which runs it where it stands.
    pub execute_now: bool,
    /// The script the closure stands in, which every closure of it shares.
    pub(super) source: Arc<[char]>,
    /// Char offsets of what stands between `{:` and `:}`, or of the whole text
    /// for a script.
    pub(super) inner: Range<usize>,
    /// Char offsets of the whole closure, `()` included.
    pub span: Range<usize>,
}

impl Closure {
    /// The source between `{:` and `:}`, or the whole text for a script.
    #[must_use]
    pub fn raw_text(&self) -> String {
        self.source[self.inner.clone()].iter().collect()
    }
}

/// One executor of a closure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    /// Which form the executor was written in.
    pub kind: Kind,
    /// The name without its leading `/`; `:` for the `/:` shorthand.
    pub name: String,
    /// `key=value` arguments, in the order written.
    pub named: Vec<NamedArg>,
    /// The unnamed argument, split into parts when the command's [`Shape`] asks for it.
    ///
    /// [`Shape`]: super::Shape
    pub unnamed: Vec<Value>,
    /// Whether the previous executor's result is piped in, which `||` turns off.
    pub inject_pipe: bool,
    /// The parser flags in force where the executor was parsed.
    pub flags: Flags,
    /// Char offsets of the whole executor, leading `/` included.
    pub span: Range<usize>,
}

/// The form an executor was written in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `/name …`.
    Command,
    /// The `/:` shorthand, which runs a Quick Reply or a closure held in a variable.
    Run,
    /// `/break`, which leaves the closure, passing its argument down the pipe.
    Break,
    /// `/breakpoint |`, which stops a debugger.
    BreakPoint,
}

/// A `key=value` argument, of an executor or of a closure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedArg {
    /// The key, without the `=`.
    pub name: String,
    /// The value, or `None` for a bare `key=`.
    pub value: Option<Value>,
    /// Char offsets of key and value together.
    pub span: Range<usize>,
}

/// An argument value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    /// Text with its escapes resolved. Macros stay in it as written, for the macro
    /// engine to substitute when the script runs.
    Text {
        /// The text, with `\|`, `\{` and the other escapes resolved.
        text: String,
        /// Char offsets of each `{{…}}` in the source, nested macros included.
        macros: Vec<Range<usize>>,
        /// Char offsets of the value in the source.
        span: Range<usize>,
    },
    /// A closure passed as a value.
    Closure(Arc<Closure>),
}

impl Value {
    /// The value's char offsets in the source.
    pub fn span(&self) -> Range<usize> {
        match self {
            Self::Text { span, .. } => span.clone(),
            Self::Closure(closure) => closure.span.clone(),
        }
    }

    /// The text of a [`Value::Text`], or `None` for a closure.
    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Text { text, .. } => Some(text),
            Self::Closure(_) => None,
        }
    }
}
