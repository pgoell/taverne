use super::whitespace;

/// How deeply blocks may nest. SillyTavern has no limit and overflows its
/// stack; a server reads templates it did not write, so this one stops.
const MAX_DEPTH: usize = 128;

/// A story string, parsed into the Handlebars features a context template
/// uses: `{{field}}`, `{{{field}}}`, `{{#if}}`, `{{#unless}}`, `{{else}}`,
/// `{{trim}}`, `{{! a comment }}`, nesting, and the whitespace control around
/// all of them. A template that asks for anything else is refused by
/// [`Template::parse`] rather than rendered differently from SillyTavern.
///
/// ```
/// use taverne::prompt::template::context::handlebars::{Scope, Template};
///
/// struct Card;
/// impl Scope for Card {
///     fn value(&self, name: &str) -> Option<&str> {
///         (name == "description").then_some("A tinkerer.")
///     }
///     fn unbound(&self, name: &str) -> String {
///         format!("<{name}>")
///     }
/// }
///
/// let template = Template::parse("{{#if description}}{{description}} {{model}}{{/if}}").unwrap();
/// assert_eq!(template.render(&Card), "A tinkerer. <model>");
///
/// let why = Template::parse("{{#each rows}}{{/each}}").unwrap_err();
/// assert!(why.to_string().contains("#each"), "{why}");
/// ```
#[derive(Clone, Debug)]
pub struct Template {
    nodes: Vec<Node>,
}

/// What the names in a template stand for.
pub trait Scope {
    /// The value bound to `name`, or `None` when the story string's parameters
    /// hold no such name. An empty value is falsy, as Handlebars treats `""`,
    /// and so is a name nothing is bound to.
    fn value(&self, name: &str) -> Option<&str>;

    /// What `{{name}}` writes when nothing is bound to `name`. SillyTavern's
    /// `helperMissing` (`public/scripts/macros.js`) resolves it as a macro, so
    /// the Handlebars pass is also a macro pass for every name the parameters
    /// do not carry.
    fn unbound(&self, name: &str) -> String;
}

/// Why a story string is no template taverne can render.
#[derive(Debug, thiserror::Error)]
pub enum TemplateError {
    /// A Handlebars feature no shipped or common context template uses.
    #[error("the story string uses {0}, which taverne does not support")]
    Unsupported(String),
    /// A block that never closes.
    #[error("the story string never closes {0}")]
    Unclosed(String),
    /// A close tag that names another block than the open one.
    #[error("the story string closes {open} with {close}")]
    Mismatched {
        /// The open tag.
        open: String,
        /// The close tag that does not match it.
        close: String,
    },
    /// A close or `{{else}}` tag with no block around it.
    #[error("the story string has {0} with no block to close")]
    Stray(String),
    /// A `{{` with no `}}` after it.
    #[error("the story string opens a tag it never closes with }}}}")]
    Unterminated,
    /// A block tag with no field to test.
    #[error("{0} names no field to test")]
    NoField(String),
    /// Blocks nested deeper than taverne reads.
    #[error("the story string nests blocks more than {MAX_DEPTH} deep")]
    TooDeep,
}

#[derive(Clone, Debug)]
pub(super) enum Node {
    Text(Text),
    Field { name: String, strip: Strip },
    Trim { strip: Strip },
    Comment { strip: Strip },
    Block(Block),
}

/// Literal text. The whitespace pass trims [`Text::value`] and keeps
/// [`Text::original`], because Handlebars decides what a tag strips from the
/// text as it was written, not from what an earlier strip left.
#[derive(Clone, Debug)]
pub(super) struct Text {
    pub(super) value: String,
    pub(super) original: String,
    pub(super) left_stripped: bool,
    pub(super) right_stripped: bool,
}

#[derive(Clone, Debug)]
pub(super) struct Block {
    pub(super) kind: Kind,
    pub(super) name: String,
    pub(super) program: Vec<Node>,
    pub(super) inverse: Option<Vec<Node>>,
    pub(super) open: Strip,
    pub(super) between: Strip,
    pub(super) close: Strip,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Kind {
    If,
    Unless,
}

/// The `~` of a tag, which strips every whitespace character on that side.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Strip {
    pub(super) left: bool,
    pub(super) right: bool,
}

impl Template {
    /// Parses a story string.
    pub fn parse(source: &str) -> Result<Self, TemplateError> {
        let mut parser = Parser {
            rest: source,
            depth: 0,
        };
        let (mut nodes, stop) = parser.collect()?;
        match stop {
            Stop::Source => {}
            Stop::Else(_) => return Err(TemplateError::Stray(tag("else"))),
            Stop::Close(name, _) => return Err(TemplateError::Stray(tag(&format!("/{name}")))),
        }
        whitespace::apply(&mut nodes);
        Ok(Self { nodes })
    }

    /// Renders the template, which is SillyTavern's Handlebars pass. Macros
    /// are resolved around it: over the parameters before, and over the whole
    /// output after.
    pub fn render(&self, scope: &dyn Scope) -> String {
        let mut out = String::new();
        write(&self.nodes, scope, &mut out);
        out
    }
}

impl Kind {
    fn word(self) -> &'static str {
        match self {
            Self::If => "if",
            Self::Unless => "unless",
        }
    }
}

impl Text {
    fn new(value: &str) -> Self {
        Self {
            value: value.to_owned(),
            original: value.to_owned(),
            left_stripped: false,
            right_stripped: false,
        }
    }
}

fn write(nodes: &[Node], scope: &dyn Scope, out: &mut String) {
    for node in nodes {
        match node {
            Node::Text(text) => out.push_str(&text.value),
            Node::Comment { .. } => {}
            Node::Trim { .. } => out.push_str(MARKER),
            Node::Field { name, .. } => match scope.value(name) {
                Some(found) => out.push_str(found),
                None => out.push_str(&scope.unbound(name)),
            },
            Node::Block(block) => {
                let filled = scope
                    .value(&block.name)
                    .is_some_and(|found| !found.is_empty());
                let taken = match block.kind {
                    Kind::If => filled,
                    Kind::Unless => !filled,
                };
                if taken {
                    write(&block.program, scope, out);
                } else if let Some(inverse) = &block.inverse {
                    write(inverse, scope, out);
                }
            }
        }
    }
}

/// What `{{trim}}` writes, for SillyTavern's `trim` helper puts itself back so
/// that the macro pass after Handlebars can strip it with the newlines around
/// it (`public/scripts/macros.js`).
const MARKER: &str = "{{trim}}";

struct Parser<'a> {
    rest: &'a str,
    depth: usize,
}

enum Stop {
    Source,
    Else(Strip),
    Close(String, Strip),
}

enum Tag {
    Field(String, Strip),
    Trim(Strip),
    Comment(Strip),
    Open(Kind, String, Strip),
    Else(Strip),
    Close(String, Strip),
}

impl<'a> Parser<'a> {
    fn collect(&mut self) -> Result<(Vec<Node>, Stop), TemplateError> {
        let mut nodes = Vec::new();
        loop {
            let found = self.rest.find("{{");
            let text = &self.rest[..found.unwrap_or(self.rest.len())];
            if !text.is_empty() {
                nodes.push(Node::Text(Text::new(text)));
            }
            let Some(at) = found else {
                return Ok((nodes, Stop::Source));
            };
            self.rest = &self.rest[at + 2..];
            let node = match self.tag()? {
                Tag::Close(name, strip) => return Ok((nodes, Stop::Close(name, strip))),
                Tag::Else(strip) => return Ok((nodes, Stop::Else(strip))),
                Tag::Open(kind, name, strip) => {
                    if self.depth >= MAX_DEPTH {
                        return Err(TemplateError::TooDeep);
                    }
                    self.depth += 1;
                    let block = self.block(kind, name, strip)?;
                    self.depth -= 1;
                    block
                }
                Tag::Field(name, strip) => Node::Field { name, strip },
                Tag::Trim(strip) => Node::Trim { strip },
                Tag::Comment(strip) => Node::Comment { strip },
            };
            nodes.push(node);
        }
    }

    fn block(&mut self, kind: Kind, name: String, open: Strip) -> Result<Node, TemplateError> {
        let unclosed = || TemplateError::Unclosed(tag(&format!("#{} {name}", kind.word())));
        let (program, stop) = self.collect()?;
        let (inverse, between, close) = match stop {
            Stop::Source => return Err(unclosed()),
            Stop::Close(found, close) => {
                closes(kind, &found)?;
                (None, Strip::default(), close)
            }
            Stop::Else(between) => {
                let (inverse, stop) = self.collect()?;
                match stop {
                    Stop::Source => return Err(unclosed()),
                    Stop::Else(_) => {
                        return Err(TemplateError::Unsupported(format!(
                            "a second {} in one block",
                            tag("else")
                        )));
                    }
                    Stop::Close(found, close) => {
                        closes(kind, &found)?;
                        (Some(inverse), between, close)
                    }
                }
            }
        };
        Ok(Node::Block(Block {
            kind,
            name,
            program,
            inverse,
            open,
            between,
            close,
        }))
    }

    fn tag(&mut self) -> Result<Tag, TemplateError> {
        if self.rest.starts_with("{{") {
            return Err(TemplateError::Unsupported(
                "a raw block, {{{{name}}}}".to_owned(),
            ));
        }
        let triple = self.rest.starts_with('{');
        if triple {
            self.rest = &self.rest[1..];
        }
        if let Some(rest) = self.rest.strip_prefix("!--") {
            self.rest = rest;
            let (_, strip) = tildes(self.take("--}}")?);
            return Ok(Tag::Comment(strip));
        }
        let inner = self.take(if triple { "}}}" } else { "}}" })?;
        let (body, strip) = tildes(inner);
        classify(body.trim(), strip)
    }

    fn take(&mut self, closing: &str) -> Result<&'a str, TemplateError> {
        let at = self.rest.find(closing).ok_or(TemplateError::Unterminated)?;
        let inner = &self.rest[..at];
        self.rest = &self.rest[at + closing.len()..];
        Ok(inner)
    }
}

fn tag(body: &str) -> String {
    format!("{{{{{body}}}}}")
}

fn closes(kind: Kind, found: &str) -> Result<(), TemplateError> {
    if found == kind.word() {
        return Ok(());
    }
    Err(TemplateError::Mismatched {
        open: tag(&format!("#{}", kind.word())),
        close: tag(&format!("/{found}")),
    })
}

fn tildes(inner: &str) -> (&str, Strip) {
    let (inner, left) = match inner.strip_prefix('~') {
        Some(rest) => (rest, true),
        None => (inner, false),
    };
    let (inner, right) = match inner.strip_suffix('~') {
        Some(rest) => (rest, true),
        None => (inner, false),
    };
    (inner, Strip { left, right })
}

fn classify(body: &str, strip: Strip) -> Result<Tag, TemplateError> {
    if body.starts_with('!') {
        return Ok(Tag::Comment(strip));
    }
    if let Some(found) = unsupported(body) {
        return Err(TemplateError::Unsupported(found.to_owned()));
    }
    if let Some(rest) = body.strip_prefix('#') {
        return opening(rest, strip);
    }
    if let Some(rest) = body.strip_prefix('/') {
        return Ok(Tag::Close(rest.trim().to_owned(), strip));
    }
    match body {
        "else" => Ok(Tag::Else(strip)),
        "trim" => Ok(Tag::Trim(strip)),
        _ => Ok(Tag::Field(field(body)?, strip)),
    }
}

fn unsupported(body: &str) -> Option<&'static str> {
    let found = if body == "^" {
        "{{^}}, the shorthand for {{else}}"
    } else if body.starts_with('^') {
        "an inverted section, {{^name}}"
    } else if body.starts_with('>') {
        "a partial, {{> name}}"
    } else if body.starts_with('&') {
        "{{& name}}"
    } else if body == "else if" || body.starts_with("else if ") {
        "a chained else, {{else if name}}"
    } else if body.contains('(') {
        "a subexpression, {{helper (other)}}"
    } else if body.contains('=') {
        "a hash argument, {{#if name other=1}}"
    } else if body.contains("as |") {
        "a block parameter, as |name|"
    } else if body.contains('"') || body.contains('\'') {
        "a literal argument, {{#if \"name\"}}"
    } else if body.contains('[') {
        "a segment literal, {{[a name]}}"
    } else if body.contains('@') {
        "a data variable, {{@root}}"
    } else if body.contains('.') {
        "a path, {{name.inner}}"
    } else {
        return None;
    };
    Some(found)
}

fn opening(rest: &str, strip: Strip) -> Result<Tag, TemplateError> {
    let mut words = rest.split_whitespace();
    let kind = match words.next().unwrap_or_default() {
        "if" => Kind::If,
        "unless" => Kind::Unless,
        other => return Err(TemplateError::Unsupported(format!("#{other}"))),
    };
    let Some(name) = words.next() else {
        return Err(TemplateError::NoField(tag(&format!("#{}", kind.word()))));
    };
    if words.next().is_some() {
        return Err(TemplateError::Unsupported(format!(
            "more than one argument to #{}",
            kind.word()
        )));
    }
    Ok(Tag::Open(kind, field(name)?, strip))
}

fn field(body: &str) -> Result<String, TemplateError> {
    let mut words = body.split_whitespace();
    let Some(name) = words.next() else {
        return Err(TemplateError::NoField(tag("")));
    };
    if words.next().is_some() {
        return Err(TemplateError::Unsupported(format!(
            "an argument, {}",
            tag(body)
        )));
    }
    if !name
        .chars()
        .all(|found| found.is_ascii_alphanumeric() || found == '_' || found == '-')
    {
        return Err(TemplateError::Unsupported(tag(name)));
    }
    Ok(name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::{MAX_DEPTH, Template, TemplateError};

    fn nested(count: usize) -> String {
        format!("{}x{}", "{{#if a}}".repeat(count), "{{/if}}".repeat(count))
    }

    #[test]
    fn blocks_nested_past_the_limit_are_refused() {
        assert!(Template::parse(&nested(MAX_DEPTH)).is_ok());
        for source in [
            nested(MAX_DEPTH + 1),
            nested(5_000),
            "{{#if a}}{{else}}".repeat(5_000),
        ] {
            assert!(matches!(
                Template::parse(&source),
                Err(TemplateError::TooDeep)
            ));
        }
    }
}
