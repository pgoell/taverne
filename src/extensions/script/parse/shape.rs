/// What a command's definition tells the parser about its unnamed argument.
///
/// The fields are SillyTavern's `SlashCommand` properties, and the default is a
/// command that declares no unnamed argument at all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shape {
    /// Whether the command declares an unnamed argument (`unnamedArgumentList`).
    /// Without one, [`split_unnamed`](Self::split_unnamed) has no effect.
    pub takes_unnamed: bool,
    /// `splitUnnamedArgument`: split the unnamed argument on whitespace into parts.
    pub split_unnamed: bool,
    /// `splitUnnamedArgumentCount`: how many parts to split off before the rest
    /// becomes one value.
    pub split_unnamed_count: Option<usize>,
    /// `rawQuotes`: keep the quotes of a quoted unnamed argument instead of
    /// unwrapping it. A `raw=` named argument overrides this per call.
    pub raw_quotes: bool,
}

impl Shape {
    /// A command that declares no unnamed argument at all.
    pub const NONE: Self = Self {
        takes_unnamed: false,
        split_unnamed: false,
        split_unnamed_count: None,
        raw_quotes: false,
    };

    /// A command that takes one unnamed argument whole.
    pub const WHOLE: Self = Self {
        takes_unnamed: true,
        split_unnamed: false,
        split_unnamed_count: None,
        raw_quotes: false,
    };

    /// A command that splits its unnamed argument on whitespace, as `/add` does.
    pub const SPLIT: Self = Self {
        takes_unnamed: true,
        split_unnamed: true,
        split_unnamed_count: None,
        raw_quotes: false,
    };

    /// A command that splits `count` parts off its unnamed argument and takes the
    /// rest whole, as `/let` does with one.
    pub const fn split_count(count: usize) -> Self {
        Self {
            split_unnamed_count: Some(count),
            ..Self::SPLIT
        }
    }
}

/// Where the parser looks up a command's [`Shape`].
///
/// A name the lookup does not know is an unknown command, which SillyTavern rejects
/// while parsing, so this parser does too. The names the parser registers itself
/// (`parser-flag`, `/`, `#`, `breakpoint`, `break`) need no entry.
///
/// Any `Fn(&str) -> Option<Shape>` is a lookup:
///
/// ```
/// use taverne::extensions::script::parse::{Shape, Shapes};
///
/// let shapes = |name: &str| match name {
///     "echo" => Some(Shape {
///         raw_quotes: true,
///         ..Shape::WHOLE
///     }),
///     "let" => Some(Shape::split_count(1)),
///     _ => None,
/// };
/// assert_eq!(shapes.shape("let"), Some(Shape::split_count(1)));
/// assert_eq!(shapes.shape("nope"), None);
/// ```
pub trait Shapes {
    /// The shape of the command called `name`, or `None` when there is no such command.
    fn shape(&self, name: &str) -> Option<Shape>;
}

impl<F: Fn(&str) -> Option<Shape>> Shapes for F {
    fn shape(&self, name: &str) -> Option<Shape> {
        self(name)
    }
}

/// The commands SillyTavern's parser registers for itself, which every script can use.
pub(super) fn built_in(name: &str) -> Option<Shape> {
    match name {
        "parser-flag" => Some(Shape::SPLIT),
        "/" | "#" | "break" => Some(Shape::WHOLE),
        "breakpoint" => Some(Shape::default()),
        _ => None,
    }
}
