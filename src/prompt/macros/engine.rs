use std::cell::Cell;
use std::ops::Range;

use super::chance;
use super::context::Context;
use super::context::variables::Variables;
use super::parse::{self, Call, Node};
use super::registry::{self, Lookup};

/// Resolves every macro in `text` against `context` and `variables`.
///
/// One pass, as in SillyTavern's current engine: what a macro returns is text,
/// never scanned for macros again. A macro nested in an argument is resolved
/// first, both `{{name::a::b}}` and `{{name a}}` pass arguments, names match
/// ignoring case, `{{// ...}}` is a comment, `\{` and `\}` lose their backslash,
/// and a name the engine does not know stays in the text as it was written.
///
/// The `{{setvar}}` family writes into `variables` where it stands, so a later
/// `{{getvar}}` in the same text reads what it wrote. The caller hands the same
/// store to every text of one prompt and saves the two stores afterwards.
///
/// ```
/// use taverne::prompt::macros::context::Context;
/// use taverne::prompt::macros::context::variables::Variables;
/// use taverne::prompt::macros::engine::evaluate;
///
/// let context = Context {
///     user: "Ada".to_owned(),
///     char: "Bob".to_owned(),
///     ..Context::default()
/// };
/// let mut variables = Variables::default();
/// assert_eq!(
///     evaluate("{{USER}} meets {{char}}.", &context, &mut variables),
///     "Ada meets Bob.",
/// );
/// assert_eq!(
///     evaluate("{{unknown}} stays", &context, &mut variables),
///     "{{unknown}} stays",
/// );
/// assert_eq!(
///     evaluate("{{setvar::mood::warm}}{{getvar::mood}}", &context, &mut variables),
///     "warm",
/// );
/// assert_eq!(variables.chat()["mood"], "warm");
/// ```
pub fn evaluate(text: &str, context: &Context, variables: &mut Variables) -> String {
    evaluate_with(text, context, variables, &|value| value)
}

/// [`evaluate`], with each value a macro answers passed through `each` before
/// it goes in, as SillyTavern's `postProcessFn` is. A regex script's find
/// pattern escapes the values this way, so a name matches itself.
///
/// ```
/// use taverne::prompt::macros::context::Context;
/// use taverne::prompt::macros::context::variables::Variables;
/// use taverne::prompt::macros::engine::evaluate_with;
///
/// let context = Context {
///     user: "Ada".to_owned(),
///     ..Context::default()
/// };
/// let loud = |value: String| value.to_uppercase();
/// assert_eq!(
///     evaluate_with("hi {{user}}", &context, &mut Variables::default(), &loud),
///     "hi ADA",
/// );
/// ```
pub fn evaluate_with(
    text: &str,
    context: &Context,
    variables: &mut Variables,
    each: &dyn Fn(String) -> String,
) -> String {
    if text.is_empty() {
        return String::new();
    }
    let prepared = legacy_markers(&legacy_time(text));
    let nodes = parse::parse(&prepared);
    let mut walker = Walker {
        text: &prepared,
        context,
        variables,
        original_used: Cell::new(false),
        drawn: Cell::new(0),
        content: chance::string_hash(text),
        each,
    };
    drop_trim_markers(&unescape_braces(&walker.run(&nodes)))
}

struct Walker<'a> {
    text: &'a str,
    context: &'a Context,
    variables: &'a mut Variables,
    original_used: Cell<bool>,
    drawn: Cell<u64>,
    content: f64,
    each: &'a dyn Fn(String) -> String,
}

impl Walker<'_> {
    fn run(&mut self, nodes: &[Node]) -> String {
        let mut out = String::new();
        for item in items(nodes) {
            match item {
                Item::Literal(span) => out.push_str(&self.text[span]),
                Item::Call { call, block } => out.push_str(&self.resolve(call, block.as_ref())),
            }
        }
        out
    }

    fn resolve(&mut self, call: &Call, block: Option<&Block>) -> String {
        let mut args: Vec<String> = call.args.iter().map(|arg| self.run(&arg.nodes)).collect();
        let in_braces = args.len();
        if let Some(block) = block {
            let content = self.run(block.content);
            args.push(if call.preserve_whitespace {
                content
            } else {
                trim_block(&content)
            });
        }
        let found = registry::find(&call.name).filter(|def| def.accepts(&args));
        let Some(def) = found else {
            return self.as_written(call, block, &args[..in_braces]);
        };
        let mut lookup = Lookup {
            args: &args,
            context: self.context,
            variables: &mut *self.variables,
            scoped: block.is_some(),
            original_used: &self.original_used,
            offset: self.text[..call.span.start].encode_utf16().count(),
            content: self.content,
            drawn: &self.drawn,
        };
        let answered = (def.look_up)(&mut lookup).map(self.each);
        answered.unwrap_or_else(|| self.as_written(call, block, &args[..in_braces]))
    }

    /// The call as it stands in the text, except that the macros nested in its
    /// arguments are resolved. SillyTavern keeps an unknown or failing call this
    /// way, so `{{unknown::{{user}}}}` becomes `{{unknown::Ada}}`.
    fn as_written(&self, call: &Call, block: Option<&Block>, args: &[String]) -> String {
        let mut out = String::from("{{");
        let mut cursor = call.inner.start;
        for (arg, value) in call.args.iter().zip(args) {
            out.push_str(&self.text[cursor..arg.span.start]);
            out.push_str(value);
            cursor = arg.span.end;
        }
        out.push_str(&self.text[cursor..call.inner.end]);
        out.push_str("}}");
        if let Some(block) = block {
            out.push_str(&self.text[block.span.clone()]);
            out.push_str(&self.text[block.closing.clone()]);
        }
        out
    }
}

/// A run of nodes once the `{{name}}...{{/name}}` pairs are found.
enum Item<'n> {
    /// Characters that go out unchanged, text or a call that has to stay.
    Literal(Range<usize>),
    Call {
        call: &'n Call,
        block: Option<Block<'n>>,
    },
}

/// What a pair of tags wraps.
struct Block<'n> {
    content: &'n [Node],
    span: Range<usize>,
    closing: Range<usize>,
}

/// What pairing decided about one call.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    /// A call on its own.
    Plain,
    /// Opens a block whose closing tag is this call.
    Opens(usize),
    /// Half of a pair the macro cannot take, or a closing tag with no opener.
    /// SillyTavern leaves both halves of such a pair in the text.
    Stays,
    /// Inside another call's block, which resolves it.
    Nested,
}

fn items(nodes: &[Node]) -> Vec<Item<'_>> {
    let calls: Vec<(usize, &Call)> = nodes
        .iter()
        .enumerate()
        .filter_map(|(at, node)| match node {
            Node::Call(call) => Some((at, call)),
            Node::Text(_) => None,
        })
        .collect();
    let roles = roles(&calls);
    let mut by_node = vec![Role::Plain; nodes.len()];
    for (slot, &(at, _)) in calls.iter().enumerate() {
        by_node[at] = roles[slot];
    }

    let mut out = Vec::new();
    let mut at = 0;
    while at < nodes.len() {
        let call = match &nodes[at] {
            Node::Text(span) => {
                out.push(Item::Literal(span.clone()));
                at += 1;
                continue;
            }
            Node::Call(call) => call,
        };
        match by_node[at] {
            Role::Opens(slot) => {
                let (close_at, closing) = calls[slot];
                let block = Block {
                    content: &nodes[at + 1..close_at],
                    span: call.span.end..closing.span.start,
                    closing: closing.span.clone(),
                };
                out.push(Item::Call {
                    call,
                    block: Some(block),
                });
                at = close_at + 1;
            }
            Role::Stays => {
                out.push(Item::Literal(call.span.clone()));
                at += 1;
            }
            Role::Plain | Role::Nested => {
                out.push(Item::Call { call, block: None });
                at += 1;
            }
        }
    }
    out
}

/// Pairs each opening tag with its closing tag, outermost first, the way
/// SillyTavern's walker does (`MacroCstWalker.js`, `#processScopedMacros`).
fn roles(calls: &[(usize, &Call)]) -> Vec<Role> {
    let mut roles = vec![Role::Plain; calls.len()];
    for open in 0..calls.len() {
        if calls[open].1.closing || roles[open] != Role::Plain {
            continue;
        }
        let Some(close) = matching_close(calls, &roles, open) else {
            continue;
        };
        if opens_block(calls[open].1) {
            roles[open] = Role::Opens(close);
            for role in &mut roles[open + 1..=close] {
                *role = Role::Nested;
            }
        } else {
            roles[open] = Role::Stays;
            roles[close] = Role::Stays;
        }
    }
    for (slot, (_, call)) in calls.iter().enumerate() {
        if call.closing && roles[slot] == Role::Plain {
            roles[slot] = Role::Stays;
        }
    }
    roles
}

/// The closing tag that belongs to the opener at `open`, counting the depth of
/// the tags of the same name in between. Only an opener that could still take a
/// block adds depth, because one that already has all its arguments needs no
/// closing tag and so cannot hide the tag this opener is looking for.
fn matching_close(calls: &[(usize, &Call)], roles: &[Role], open: usize) -> Option<usize> {
    let name = &calls[open].1.name;
    let mut depth = 1usize;
    for (slot, (_, call)) in calls.iter().enumerate().skip(open + 1) {
        if roles[slot] != Role::Plain || !call.name.eq_ignore_ascii_case(name) {
            continue;
        }
        if !call.closing {
            depth += usize::from(opens_block(call));
            continue;
        }
        depth -= 1;
        if depth == 0 {
            return Some(slot);
        }
    }
    None
}

/// Whether a pair may hand its content to this call as one more argument. An
/// unknown name cannot: SillyTavern does pair it and then writes a mangled
/// `{{unknown}}content}}`, where issue #18 asks for the text to stay as it is.
fn opens_block(call: &Call) -> bool {
    registry::find(&call.name).is_some_and(|def| def.accepts_block(call.args.len()))
}

/// Trims a block's content and takes the first non-empty line's indentation off
/// every line (`MacroEngine.js`, `trimScopedContent`).
fn trim_block(content: &str) -> String {
    let indent = content
        .split('\n')
        .find(|line| !line.trim().is_empty())
        .map_or(0, |line| {
            line.len() - line.trim_start_matches([' ', '\t']).len()
        });
    if indent == 0 {
        return content.trim().to_owned();
    }
    content
        .split('\n')
        .map(|line| {
            let stripped = line.trim_start_matches([' ', '\t']);
            if line.len() - stripped.len() >= indent {
                &line[indent..]
            } else {
                stripped
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}

/// Rewrites `{{time_UTC+2}}`, which SillyTavern's parser never sees, into the
/// `{{time::UTC+2}}` its `{{time}}` macro takes. This runs before
/// [`legacy_markers`], as SillyTavern's own two pre-processors do, and the
/// offset `{{pick}}` seeds on counts from the text both have rewritten.
///
/// The offset travels as it was written, down to its case, so `{{time_utc+2}}`
/// arrives at a macro whose own pattern wants `UTC` and answers the local time.
fn legacy_time(text: &str) -> String {
    const OPEN: &str = "{{time_";
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = find_ignoring_case(rest, OPEN) {
        out.push_str(&rest[..at]);
        let after = &rest[at + OPEN.len()..];
        match utc_spec(after) {
            Some(spec) => {
                out.push_str("{{time::");
                out.push_str(spec);
                out.push_str("}}");
                rest = &after[spec.len() + 2..];
            }
            None => {
                out.push_str(OPEN);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// The `UTC±(offset)` that `{{time_` opens, when `}}` closes it right after.
fn utc_spec(text: &str) -> Option<&str> {
    const UTC: usize = 3;
    if !text.get(..UTC)?.eq_ignore_ascii_case("UTC") {
        return None;
    }
    let signed = text[UTC..].strip_prefix(['+', '-'])?;
    let digits = signed.len()
        - signed
            .trim_start_matches(|byte: char| byte.is_ascii_digit())
            .len();
    let end = UTC + 1 + digits;
    if digits == 0 || !text[end..].starts_with("}}") {
        return None;
    }
    Some(&text[..end])
}

/// Rewrites the markers SillyTavern kept from before it had macros, so they go
/// through the engine as the macros they stand for
/// (`MacroEngine.js`, `#registerCorePreProcessors`).
fn legacy_markers(text: &str) -> String {
    const MARKERS: [(&str, &str); 5] = [
        ("<USER>", "{{user}}"),
        ("<BOT>", "{{char}}"),
        ("<CHAR>", "{{char}}"),
        ("<GROUP>", "{{group}}"),
        ("<CHARIFNOTGROUP>", "{{charIfNotGroup}}"),
    ];
    MARKERS
        .iter()
        .fold(text.to_owned(), |text, (marker, call)| {
            replace_ignoring_case(&text, marker, call)
        })
}

fn replace_ignoring_case(text: &str, needle: &str, with: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = find_ignoring_case(rest, needle) {
        out.push_str(&rest[..at]);
        out.push_str(with);
        rest = &rest[at + needle.len()..];
    }
    out.push_str(rest);
    out
}

/// Only for an all-ASCII needle, so that a hit always lands on a character
/// boundary.
fn find_ignoring_case(text: &str, needle: &str) -> Option<usize> {
    text.as_bytes()
        .windows(needle.len())
        .position(|window| window.eq_ignore_ascii_case(needle.as_bytes()))
}

/// Takes the backslash off `\{` and `\}`. SillyTavern does this after resolving,
/// because `\{\{` never looked like a macro opener to the parser in the first
/// place, so only the backslashes are left to remove.
fn unescape_braces(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('\\') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        if after.starts_with('{') || after.starts_with('}') {
            out.push_str(&after[..1]);
            rest = &after[1..];
        } else {
            out.push('\\');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

const MARKER: &str = "{{trim}}";

/// Removes every `{{trim}}` left in the text, with the newlines on both sides.
///
/// `{{trim}}` reaches past its own braces, which the engine cannot express, so
/// SillyTavern has the macro write itself back and strips it here instead
/// (`MacroEngine.js`, `#registerCorePostProcessors`). This runs after
/// unescaping, so a `{{trim}}` written as `\{\{trim\}\}` to get past the parser
/// disappears here, and so does one that a macro returned.
fn drop_trim_markers(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut kept = 0;
    while let Some(found) = find_marker(text, kept) {
        out.push_str(&text[kept..newlines_before(text, found, kept)]);
        kept = newlines_after(text, found + MARKER.len());
    }
    out.push_str(&text[kept..]);
    out
}

fn find_marker(text: &str, from: usize) -> Option<usize> {
    text[from..].match_indices("{{").find_map(|(at, _)| {
        let start = from + at;
        text[start..]
            .get(..MARKER.len())
            .filter(|found| found.eq_ignore_ascii_case(MARKER))
            .map(|_| start)
    })
}

fn newlines_before(text: &str, mut at: usize, floor: usize) -> usize {
    let bytes = text.as_bytes();
    while at > floor && bytes[at - 1] == b'\n' {
        at -= 1;
        if at > floor && bytes[at - 1] == b'\r' {
            at -= 1;
        }
    }
    at
}

fn newlines_after(text: &str, mut at: usize) -> usize {
    let bytes = text.as_bytes();
    loop {
        let after_cr = if bytes.get(at) == Some(&b'\r') {
            at + 1
        } else {
            at
        };
        if bytes.get(after_cr) != Some(&b'\n') {
            return at;
        }
        at = after_cr + 1;
    }
}
