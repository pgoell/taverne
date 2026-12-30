use std::collections::HashSet;
use std::ops::Range;

/// How deeply macros may nest in one another's arguments. SillyTavern has no
/// limit and overflows its stack; a macro past this one stays literal text.
const MAX_DEPTH: usize = 128;

/// One stretch of a text: characters that stay as they are, or a macro call.
pub(super) enum Node {
    Text(Range<usize>),
    Call(Call),
}

/// A `{{...}}` call with its arguments already split.
pub(super) struct Call {
    /// The whole call, braces included.
    pub(super) span: Range<usize>,
    /// What stands between the braces.
    pub(super) inner: Range<usize>,
    /// The name as written; callers compare it case-insensitively.
    pub(super) name: String,
    /// The `/` flag, which closes a block opened by the same name.
    pub(super) closing: bool,
    /// The `#` flag, which keeps a block's content untrimmed.
    pub(super) preserve_whitespace: bool,
    pub(super) args: Vec<Arg>,
}

/// One argument. Its span is already stripped of the whitespace around it,
/// because SillyTavern's lexer drops whitespace tokens inside a macro and then
/// measures an argument from its first to its last kept token.
pub(super) struct Arg {
    pub(super) span: Range<usize>,
    pub(super) nodes: Vec<Node>,
}

/// Splits a text into literal stretches and macro calls.
///
/// A `{{` that never closes, a name that is not an identifier, and the variable
/// shorthands `{{.name}}` and `{{$name}}` all stay literal: the `{{` becomes
/// text and scanning goes on just after it, so a complete macro nested inside
/// an unfinished one is still found. That is what SillyTavern's parser arrives
/// at by flattening an unfinished macro back into plain text
/// (`public/scripts/macros/engine/MacroCstWalker.js`,
/// `#flattenIncompleteMacro`).
pub(super) fn parse(text: &str) -> Vec<Node> {
    Parser {
        text,
        pos: 0,
        depth: 0,
        known_unclosed_starts: HashSet::new(),
    }
    .nodes(Stop::EndOfText)
}

/// Where a run of nodes ends.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stop {
    /// The end of the whole text.
    EndOfText,
    /// The closing braces of the macro being read.
    Braces,
    /// The closing braces, or the `::` that starts the next argument.
    BracesOrSeparator,
}

#[derive(Default)]
struct Flags {
    closing: bool,
    preserve_whitespace: bool,
}

struct Parser<'a> {
    text: &'a str,
    pos: usize,
    depth: usize,
    known_unclosed_starts: HashSet<usize>,
}

impl<'a> Parser<'a> {
    fn rest(&self) -> &'a str {
        &self.text[self.pos..]
    }

    fn at_stop(&self, stop: Stop) -> bool {
        let rest = self.rest();
        match stop {
            Stop::EndOfText => rest.is_empty(),
            Stop::Braces => rest.is_empty() || rest.starts_with("}}"),
            Stop::BracesOrSeparator => {
                rest.is_empty() || rest.starts_with("}}") || rest.starts_with("::")
            }
        }
    }

    fn skip_whitespace(&mut self) {
        let kept = self.rest().trim_start();
        self.pos = self.text.len() - kept.len();
    }

    /// Reads text and calls up to `stop`.
    ///
    /// A `{` that sits right before `{{` is text on its own, as SillyTavern's
    /// lexer has it, so `{{{char}}` is a literal brace followed by a macro.
    fn nodes(&mut self, stop: Stop) -> Vec<Node> {
        let mut nodes = Vec::new();
        let mut text_start = self.pos;
        while !self.at_stop(stop) {
            let rest = self.rest();
            if rest.starts_with('{') && rest[1..].starts_with("{{") {
                self.pos += 1;
                continue;
            }
            if !rest.starts_with("{{") {
                self.pos += rest.chars().next().map_or(0, char::len_utf8);
                continue;
            }
            let start = self.pos;
            match self.call() {
                Some(call) => {
                    push_text(&mut nodes, text_start..start);
                    nodes.push(Node::Call(call));
                    text_start = self.pos;
                }
                None if self.abort_enclosing_unclosed(start) => {}
                None => self.pos = start + 2,
            }
        }
        push_text(&mut nodes, text_start..self.pos);
        nodes
    }

    fn abort_enclosing_unclosed(&mut self, start: usize) -> bool {
        if self.depth > 0 && self.known_unclosed_starts.contains(&start) {
            self.pos = self.text.len();
            return true;
        }
        false
    }

    fn call(&mut self) -> Option<Call> {
        let start = self.pos;
        if self.depth >= MAX_DEPTH || self.known_unclosed_starts.contains(&start) {
            return None;
        }
        self.depth += 1;
        let call = self.call_body(start);
        self.depth -= 1;
        if call.is_none() && self.rest().is_empty() {
            self.known_unclosed_starts.insert(start);
        }
        call
    }

    fn call_body(&mut self, start: usize) -> Option<Call> {
        self.pos += 2;
        let inner_start = self.pos;
        let (name, flags) = self.head()?;
        let args = self.args(&name)?;
        if !self.rest().starts_with("}}") {
            return None;
        }
        let inner = inner_start..self.pos;
        self.pos += 2;
        Some(Call {
            span: start..self.pos,
            inner,
            closing: flags.closing || closes_comment(&name, &args, self.text),
            preserve_whitespace: flags.preserve_whitespace,
            name,
            args,
        })
    }

    /// Reads the flags and the name. Mirrors the tokens SillyTavern's lexer
    /// allows in its `macro_def` mode, in the same order, so that `//` wins over
    /// the `/` flag and `{{///}}` is a comment whose argument is `/`.
    fn head(&mut self) -> Option<(String, Flags)> {
        let mut flags = Flags::default();
        loop {
            let rest = self.rest();
            if rest.starts_with("}}") {
                return None;
            }
            if rest.starts_with("//") {
                self.pos += 2;
                return Some((COMMENT.to_owned(), flags));
            }
            let first = rest.chars().next()?;
            match first {
                '/' => flags.closing = true,
                '#' => flags.preserve_whitespace = true,
                '!' | '?' | '~' | '>' => {}
                _ if first.is_whitespace() => {}
                _ if first.is_ascii_alphabetic() => return Some((self.identifier(), flags)),
                _ => return None,
            }
            self.pos += first.len_utf8();
        }
    }

    fn identifier(&mut self) -> String {
        let end = self
            .rest()
            .find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_' || ch == '-'))
            .unwrap_or(self.rest().len());
        let name = self.rest()[..end].to_owned();
        self.pos += end;
        name
    }

    /// Reads the argument list in whichever of the two forms follows the name:
    /// `::` separated arguments, or a single argument introduced by a space or
    /// one colon, which may itself hold `::`.
    ///
    /// `{{name:}}` has one argument, an empty one, because SillyTavern's parser
    /// recovers from the argument the colon promised with an empty node, while
    /// `{{name }}` has none.
    fn args(&mut self, name: &str) -> Option<Vec<Arg>> {
        if name != COMMENT && !self.end_of_identifier() {
            return None;
        }
        self.skip_whitespace();
        if self.rest().starts_with("}}") {
            return Some(Vec::new());
        }
        if self.rest().starts_with("::") {
            self.pos += 2;
            return Some(self.separated_args());
        }
        let introduced = self.rest().starts_with(':');
        if introduced {
            self.pos += 1;
        }
        let arg = self.arg(Stop::Braces);
        if arg.nodes.is_empty() && !introduced {
            return Some(Vec::new());
        }
        Some(vec![arg])
    }

    /// Whether the name is followed by something that may end it. SillyTavern's
    /// lexer errors otherwise and silently drops the offending characters;
    /// taverne keeps the whole call literal instead, so a typo stays visible.
    fn end_of_identifier(&mut self) -> bool {
        let rest = self.rest();
        if rest.starts_with("}}") {
            return true;
        }
        match rest.chars().next() {
            Some(first) if first.is_whitespace() => {
                self.skip_whitespace();
                true
            }
            Some(':' | '|' | '}') => true,
            _ => false,
        }
    }

    fn separated_args(&mut self) -> Vec<Arg> {
        let mut args = vec![self.arg(Stop::BracesOrSeparator)];
        while self.rest().starts_with("::") {
            self.pos += 2;
            args.push(self.arg(Stop::BracesOrSeparator));
        }
        args
    }

    fn arg(&mut self, stop: Stop) -> Arg {
        self.skip_whitespace();
        let start = self.pos;
        let mut nodes = self.nodes(stop);
        let end = start + self.text[start..self.pos].trim_end().len();
        while nodes.last().is_some_and(|node| node_start(node) >= end) {
            nodes.pop();
        }
        if let Some(Node::Text(span)) = nodes.last_mut() {
            span.end = span.end.min(end);
        }
        Arg {
            span: start..end,
            nodes,
        }
    }
}

/// The name of the comment macro, `{{// ...}}`.
pub(super) const COMMENT: &str = "//";

/// Whether this is the closing tag of a comment block. SillyTavern's lexer
/// always reads `//` before a single `/`, so `{{///}}` arrives as the comment
/// macro with `/` as its argument; its walker detects that case the same way
/// (`MacroCstWalker.js`, `extractMacroInfo`).
fn closes_comment(name: &str, args: &[Arg], text: &str) -> bool {
    name == COMMENT
        && args
            .first()
            .is_some_and(|arg| text[arg.span.clone()].starts_with('/'))
}

fn node_start(node: &Node) -> usize {
    match node {
        Node::Text(span) => span.start,
        Node::Call(call) => call.span.start,
    }
}

fn push_text(nodes: &mut Vec<Node>, span: Range<usize>) {
    if !span.is_empty() {
        nodes.push(Node::Text(span));
    }
}

#[cfg(test)]
mod tests {
    use super::{MAX_DEPTH, Node, parse};
    use crate::prompt::macros::context::Context;
    use crate::prompt::macros::context::variables::Variables;
    use crate::prompt::macros::engine::evaluate;

    fn depth(nodes: &[Node]) -> usize {
        nodes
            .iter()
            .map(|node| match node {
                Node::Text(_) => 0,
                Node::Call(call) => {
                    1 + call
                        .args
                        .iter()
                        .map(|arg| depth(&arg.nodes))
                        .max()
                        .unwrap_or(0)
                }
            })
            .max()
            .unwrap_or(0)
    }

    #[test]
    fn repeated_unclosed_macros_stay_literal_without_exponential_work() {
        for count in [40, 5_000] {
            assert_eq!(depth(&parse(&"{{a::".repeat(count))), 0);
        }
    }

    #[test]
    fn a_macro_inside_unclosed_ones_is_still_found() {
        let text = format!("{}{{{{user}}}} and {{{{char}}}}", "{{a::".repeat(40));
        let names: Vec<String> = parse(&text)
            .into_iter()
            .filter_map(|node| match node {
                Node::Call(call) => Some(call.name),
                Node::Text(_) => None,
            })
            .collect();
        assert_eq!(names, ["user", "char"]);
    }

    #[test]
    fn macros_nested_past_the_limit_stay_literal() {
        let nested = |count: usize| format!("{}{}", "{{a::".repeat(count), "}}".repeat(count));
        assert_eq!(depth(&parse(&nested(MAX_DEPTH))), MAX_DEPTH);
        let deep = nested(3_000);
        assert_eq!(depth(&parse(&deep)), MAX_DEPTH);
        assert_eq!(
            evaluate(&deep, &Context::default(), &mut Variables::default()),
            deep
        );
    }
}
