mod args;
mod ast;
mod cursor;
mod error;
mod shape;

pub use ast::{Closure, Command, Flags, Kind, NamedArg, Value};
pub use error::{Error, Problem};
pub use shape::{Shape, Shapes};

use cursor::{Cursor, Symbol};

const CLOSURE_START: Symbol = Symbol::Text("{:");
const CLOSURE_END: Symbol = Symbol::Text(":}");
const EXECUTE_NOW: Symbol = Symbol::Text("()");
const PIPE: Symbol = Symbol::Text("|");
const QUOTE: Symbol = Symbol::Text("\"");
const LIST_START: Symbol = Symbol::Text("[");
const LIST_END: Symbol = Symbol::Text("]");
const SLASH: Symbol = Symbol::Text("/");
const RUN: Symbol = Symbol::Text("/:");
const PARSER_FLAG: Symbol = Symbol::Text("/parser-flag ");
const BLOCK_COMMENT_START: Symbol = Symbol::Text("/*");
const BLOCK_COMMENT_END: Symbol = Symbol::Text("*|");

/// How deeply closures and block comments may nest. SillyTavern has no limit and
/// overflows its stack; a server reads scripts it did not write, so this one stops.
const MAX_DEPTH: usize = 128;

/// How many macros one script may hold, because the tree keeps the place of each.
const MAX_MACROS: usize = 1 << 16;

/// Reads STscript, SillyTavern's slash command language, into a [`Closure`].
///
/// `flags` are the parser flags to start with, which `/parser-flag` then changes.
/// `shapes` says what each command does with its unnamed argument, and which
/// command names exist at all: an unknown name is a parse error, as in SillyTavern.
///
/// Macros stay in the text as written. The parser only records where they are, so
/// that the macro engine substitutes them when the script runs.
///
/// Every offset the tree carries counts `char`s, not bytes; SillyTavern counts
/// UTF-16 code units, which differ only past the basic multilingual plane.
///
/// ```
/// use taverne::extensions::script::parse::{self, Flags, Shape};
///
/// let shapes = |name: &str| match name {
///     "echo" | "pass" => Some(Shape::WHOLE),
///     _ => None,
/// };
/// let script = parse::parse("/echo Hello | /pass {{pipe}}", Flags::default(), &shapes)?;
///
/// assert_eq!(script.executors.len(), 2);
/// assert_eq!(script.executors[0].name, "echo");
/// assert_eq!(script.executors[1].unnamed[0].text(), Some("{{pipe}}"));
/// # Ok::<(), parse::Error>(())
/// ```
pub fn parse(text: &str, flags: Flags, shapes: &impl Shapes) -> Result<Closure, Error> {
    Parser {
        cur: Cursor::new(text, flags),
        shapes,
        depth: 0,
        braces: BraceCursor { at: 0, depth: 0 },
        macros_left: MAX_MACROS,
    }
    .closure(true)
}

struct Parser<'a, S: Shapes> {
    cur: Cursor,
    shapes: &'a S,
    depth: usize,
    braces: BraceCursor,
    /// How many more macros the script may hold.
    macros_left: usize,
}

#[derive(Clone, Copy)]
struct BraceCursor {
    at: usize,
    depth: usize,
}

impl<S: Shapes> Parser<'_, S> {
    fn error(&self, problem: Problem) -> Error {
        self.error_at(problem, self.cur.index())
    }

    fn error_at(&self, problem: Problem, index: usize) -> Error {
        Error::at(problem, self.cur.chars(), index)
    }

    fn closure(&mut self, is_root: bool) -> Result<Closure, Error> {
        if self.depth >= MAX_DEPTH {
            return Err(self.error(Problem::TooDeep));
        }
        self.depth += 1;
        let start = self.cur.index();
        if !is_root {
            self.cur.take_n(2);
        }
        let text_start = self.cur.index();
        let mut closure = Closure {
            arguments: Vec::new(),
            executors: Vec::new(),
            execute_now: false,
            source: self.cur.source(),
            inner: text_start..text_start,
            span: start..start,
        };
        self.cur.discard_whitespace();
        while self.test_named_argument() {
            closure.arguments.push(self.named_argument()?);
            self.cur.discard_whitespace();
        }
        self.body(&mut closure)?;
        let end = self.cur.index().min(self.cur.chars().len());
        closure.inner = text_start.min(end)..end;
        if !is_root {
            self.cur.take_n(2);
        }
        if self.cur.test_symbol(EXECUTE_NOW) {
            self.cur.take_n(2);
            closure.execute_now = true;
        }
        closure.span = start..self.cur.index();
        self.depth -= 1;
        Ok(closure)
    }

    fn body(&mut self, closure: &mut Closure) -> Result<(), Error> {
        let mut inject_pipe = true;
        while !self.test_closure_end()? {
            if self.cur.test_symbol(BLOCK_COMMENT_START) {
                self.block_comment(0)?;
            } else if self.cur.test_symbol(Symbol::Comment) {
                self.comment()?;
            } else if self.cur.test_symbol(PARSER_FLAG) {
                self.parser_flag()?;
            } else if self.test_run_shorthand() {
                closure.executors.push(self.run_shorthand()?);
                inject_pipe = true;
            } else if self.cur.test_symbol(Symbol::BreakPoint) {
                closure.executors.push(self.break_point());
            } else if self.cur.test_symbol(Symbol::Break) {
                closure.executors.push(self.break_out()?);
            } else if self.cur.test_symbol(SLASH) {
                let mut command = self.command()?;
                command.inject_pipe = inject_pipe;
                closure.executors.push(command);
                inject_pipe = true;
            } else {
                while !self.test_command_end()? {
                    self.cur.take();
                }
            }
            self.cur.discard_whitespace();
            if self.cur.test_symbol(PIPE) {
                self.cur.take();
                if self.cur.test_symbol(PIPE) {
                    inject_pipe = false;
                    self.cur.take();
                }
            }
            self.cur.discard_whitespace();
        }
        Ok(())
    }

    /// Whether the closure ends here. A script, which has no `{:` and `:}`, ends
    /// with its text; a closure that runs out of text is unclosed.
    fn test_closure_end(&mut self) -> Result<bool, Error> {
        if self.depth <= 1 {
            return Ok(self.cur.at_end());
        }
        if self.cur.index() + 1 >= self.cur.chars().len() {
            return Err(self.error(Problem::UnclosedClosure));
        }
        Ok(self.cur.test_symbol(CLOSURE_END))
    }

    fn test_command_end(&mut self) -> Result<bool, Error> {
        if self.test_closure_end()? {
            return Ok(true);
        }
        Ok(self.cur.test_symbol(PIPE) && !self.inside_macro_braces())
    }

    /// Whether more `{{` than `}}` stand before this point, which keeps a `|` inside
    /// a macro from ending the command.
    fn inside_macro_braces(&mut self) -> bool {
        let behind = &self.cur.chars()[..self.cur.index()];
        let BraceCursor { mut at, mut depth } = self.braces;
        while at + 1 < behind.len() {
            match (behind[at], behind.get(at + 1)) {
                ('{', Some('{')) => {
                    depth += 1;
                    at += 2;
                }
                ('}', Some('}')) => {
                    depth = depth.saturating_sub(1);
                    at += 2;
                }
                _ => at += 1,
            }
        }
        self.braces = BraceCursor { at, depth };
        depth > 0
    }

    fn block_comment(&mut self, depth: usize) -> Result<(), Error> {
        if depth >= MAX_DEPTH {
            return Err(self.error(Problem::TooDeep));
        }
        self.cur.take_n(2);
        while !self.test_block_comment_end()? {
            if self.cur.test_symbol(BLOCK_COMMENT_START) {
                self.block_comment(depth + 1)?;
            }
            self.cur.take();
        }
        self.cur.take_n(2);
        Ok(())
    }

    fn test_block_comment_end(&mut self) -> Result<bool, Error> {
        if self.cur.index() + 1 >= self.cur.chars().len() {
            return Err(self.error(Problem::UnclosedBlockComment));
        }
        Ok(self.cur.test_symbol(BLOCK_COMMENT_END))
    }

    fn comment(&mut self) -> Result<(), Error> {
        self.cur.take_n(2);
        while !self.test_comment_end()? {
            self.cur.take();
        }
        Ok(())
    }

    fn test_comment_end(&mut self) -> Result<bool, Error> {
        if self.cur.end_of_text() {
            return Err(self.error(Problem::UnclosedComment));
        }
        Ok(self.cur.test_symbol(PIPE))
    }

    /// `/parser-flag NAME on`, which changes how the rest of the text is read and
    /// leaves no executor behind.
    fn parser_flag(&mut self) -> Result<(), Error> {
        self.cur.take_n("/parser-flag ".len());
        let values = self.unnamed_argument(true, None, false)?;
        let Some(name) = values.first() else {
            return Err(self.error(Problem::MissingParserFlag));
        };
        let state = values.get(1).and_then(Value::text).unwrap_or("on");
        let on = ["on", "true", "1"].contains(&state.trim().to_lowercase().as_str());
        let mut flags = self.cur.flags();
        match name.text() {
            Some("STRICT_ESCAPING") => flags.strict_escaping = on,
            Some("REPLACE_GETVAR") => flags.replace_getvar = on,
            _ => return Ok(()),
        }
        self.cur.set_flags(flags);
        Ok(())
    }

    fn test_run_shorthand(&mut self) -> bool {
        self.cur.test_symbol(RUN) && !self.cur.peek_symbol(1, CLOSURE_END)
    }

    /// `/:label arg=1`, the shorthand that runs a Quick Reply or a closure held in a
    /// scoped variable. Its name is its one unnamed argument, so it takes no other.
    fn run_shorthand(&mut self) -> Result<Command, Error> {
        let start = self.cur.index();
        self.cur.take_n(2);
        let target = if self.cur.test_symbol(QUOTE) {
            self.quoted_value()?
        } else {
            self.value()?
        };
        let mut named = Vec::new();
        self.cur.discard_whitespace();
        while self.test_named_argument() {
            named.push(self.named_argument()?);
            self.cur.discard_whitespace();
        }
        self.cur.discard_whitespace();
        if !self.test_command_end()? {
            return Err(self.error(Problem::UnexpectedEndOfCommand(":".to_owned())));
        }
        Ok(Command {
            kind: Kind::Run,
            name: ":".to_owned(),
            named,
            unnamed: vec![target],
            inject_pipe: true,
            flags: self.cur.flags(),
            span: start..self.cur.index(),
        })
    }

    fn break_point(&mut self) -> Command {
        let start = self.cur.index();
        self.cur.take_n("/breakpoint".len());
        Command {
            kind: Kind::BreakPoint,
            name: "breakpoint".to_owned(),
            named: Vec::new(),
            unnamed: Vec::new(),
            inject_pipe: true,
            flags: self.cur.flags(),
            span: start..self.cur.index(),
        }
    }

    fn break_out(&mut self) -> Result<Command, Error> {
        let start = self.cur.index();
        self.cur.take_n("/break".len());
        self.cur.discard_whitespace();
        let unnamed = if self.test_command_end()? {
            Vec::new()
        } else {
            self.unnamed_argument(false, None, false)?
        };
        Ok(Command {
            kind: Kind::Break,
            name: "break".to_owned(),
            named: Vec::new(),
            unnamed,
            inject_pipe: true,
            flags: self.cur.flags(),
            span: start..self.cur.index(),
        })
    }

    fn command(&mut self) -> Result<Command, Error> {
        let start = self.cur.index();
        let flags = self.cur.flags();
        self.cur.take();
        let mut name = String::new();
        while !self.cur.char().is_some_and(char::is_whitespace) && !self.test_command_end()? {
            if let Some(char) = self.cur.take() {
                name.push(char);
            }
        }
        self.cur.discard_whitespace();
        let shape = self.look_up(&name, start)?;
        let mut named = Vec::new();
        while self.test_named_argument() {
            named.push(self.named_argument()?);
            self.cur.discard_whitespace();
        }
        self.cur.discard_whitespace();
        let unnamed = if self.test_command_end()? {
            Vec::new()
        } else {
            let split = shape.takes_unnamed && shape.split_unnamed;
            self.unnamed_argument(split, shape.split_unnamed_count, raw_quotes(shape, &named))?
        };
        if !self.test_command_end()? {
            return Err(self.error(Problem::UnexpectedEndOfCommand(name)));
        }
        Ok(Command {
            kind: Kind::Command,
            name,
            named,
            unnamed,
            inject_pipe: true,
            flags,
            span: start..self.cur.index(),
        })
    }

    /// The shape of `name`, or an error pointing at the `/` the name followed.
    /// SillyTavern points `name.length` chars back from wherever reading the
    /// arguments began, which lands inside the name once it skipped whitespace.
    fn look_up(&self, name: &str, start: usize) -> Result<Shape, Error> {
        shape::built_in(name)
            .or_else(|| self.shapes.shape(name))
            .ok_or_else(|| self.error_at(Problem::UnknownCommand(name.to_owned()), start))
    }
}

/// Whether a quoted unnamed argument keeps its quotes: the command's own setting,
/// which a `raw=` argument overrides when the command has the setting at all.
fn raw_quotes(shape: Shape, named: &[NamedArg]) -> bool {
    let Some(given) = named.iter().find(|arg| arg.name == "raw") else {
        return shape.raw_quotes;
    };
    if !shape.raw_quotes {
        return false;
    }
    let state = given
        .value
        .as_ref()
        .and_then(Value::text)
        .unwrap_or_default();
    !["off", "false", "0"].contains(&state.trim().to_lowercase().as_str())
}
