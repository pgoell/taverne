/// The markers SillyTavern rewrites before and after the engine runs.
mod markers;

use std::cell::Cell;
use std::ops::Range;

use super::chance;
use super::context::variables::Variables;
use super::context::{Context, Rules};
use super::parse::{self, Call, Node};
use super::registry::{self, Lookup, Phase};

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
/// [`Rules::Legacy`] in the context trades all of that for the order the engine
/// before this one resolved in.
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
    let prepared = markers::prepare(text);
    let run = Run {
        context,
        content: chance::string_hash(text),
        original_used: Cell::new(false),
        drawn: Cell::new(0),
        each,
    };
    let resolved = resolve(&prepared, 0, context.rules, &run, variables);
    markers::finish(&resolved)
}

/// The most text, in bytes, one pass of the engine writes. SillyTavern has no
/// limit, but a card repeating `{{getvar::a}}` over a long value would
/// otherwise ask for gigabytes. A pass that reaches it stops there, and the text
/// it wrote is cut at this length.
pub const MAX_OUTPUT_BYTES: usize = 1 << 23;

/// What every macro of one call of [`evaluate`] reads, and what the macros that
/// may only answer once count in.
struct Run<'a> {
    context: &'a Context,
    /// The hash of the text the engine was handed, which `{{pick}}` seeds on.
    content: f64,
    original_used: Cell<bool>,
    drawn: Cell<u64>,
    each: &'a dyn Fn(String) -> String,
}

/// Resolves `text`, which starts at `base` in the text the engine was handed,
/// under `rules`: in one pass, or once per [`Phase`] in [`Phase::ORDER`], each
/// pass reading what the passes before it wrote.
fn resolve(text: &str, base: usize, rules: Rules, run: &Run, variables: &mut Variables) -> String {
    match rules {
        Rules::Current => one_pass(text, base, None, run, variables),
        Rules::Legacy => Phase::ORDER.iter().fold(text.to_owned(), |text, &phase| {
            one_pass(&text, base, Some(phase), run, variables)
        }),
    }
}

/// Resolves the macros of one phase over `text`, or every macro at once when
/// `phase` is `None`.
fn one_pass(
    text: &str,
    base: usize,
    phase: Option<Phase>,
    run: &Run,
    variables: &mut Variables,
) -> String {
    let nodes = parse::parse(text);
    let mut walker = Walker {
        run,
        text,
        base,
        phase,
        variables,
    };
    walker.walk(&nodes)
}

struct Walker<'a> {
    run: &'a Run<'a>,
    text: &'a str,
    /// Where `text` starts in the text the engine was handed, counted in UTF-16
    /// code units, so that a `{{pick}}` a macro resolved itself seeds on the
    /// place that macro stands at.
    base: usize,
    /// Which macros this pass resolves, or `None` for all of them.
    phase: Option<Phase>,
    variables: &'a mut Variables,
}

impl registry::Engine for Walker<'_> {
    fn resolve(&mut self, text: &str, at: usize) -> String {
        let rules = match self.phase {
            None => Rules::Current,
            Some(_) => Rules::Legacy,
        };
        resolve(text, at, rules, self.run, self.variables)
    }

    fn trim_content(&self, text: &str) -> String {
        trim_block(text)
    }

    fn variables(&mut self) -> &mut Variables {
        self.variables
    }
}

impl Walker<'_> {
    fn walk(&mut self, nodes: &[Node]) -> String {
        let mut out = String::new();
        for item in items(nodes) {
            match item {
                Item::Literal(span) => out.push_str(&self.text[span]),
                Item::Call { call, block } => out.push_str(&self.resolve(call, block.as_ref())),
            }
            if out.len() > MAX_OUTPUT_BYTES {
                let mut end = MAX_OUTPUT_BYTES;
                while !out.is_char_boundary(end) {
                    end -= 1;
                }
                out.truncate(end);
                break;
            }
        }
        out
    }

    fn resolve(&mut self, call: &Call, block: Option<&Block>) -> String {
        let Some(found) = registry::find(&call.name) else {
            let args = self.arguments(call);
            return self.as_written(call, block, &args);
        };
        if self.phase.is_some_and(|phase| phase != found.phase) {
            return self.deferred(call, block);
        }
        let mut args = if found.def.delayed {
            call.args
                .iter()
                .map(|arg| self.text[arg.span.clone()].to_owned())
                .collect()
        } else {
            self.arguments(call)
        };
        let in_braces = args.len();
        if let Some(block) = block {
            let content = self.content_of(block, call.preserve_whitespace, found.def.delayed);
            args.push(content);
        }
        if !found.def.accepts(&args) {
            return self.as_written(call, block, &args[..in_braces]);
        }
        let answered = {
            let (run, offset) = (self.run, self.offset_of(call.span.start));
            let mut lookup = Lookup {
                args: &args,
                context: run.context,
                scoped: block.is_some(),
                preserve_whitespace: call.preserve_whitespace,
                original_used: &run.original_used,
                offset,
                content: run.content,
                drawn: &run.drawn,
                engine: self,
            };
            (found.def.look_up)(&mut lookup).map(run.each)
        };
        answered.unwrap_or_else(|| self.as_written(call, block, &args[..in_braces]))
    }

    fn arguments(&mut self, call: &Call) -> Vec<String> {
        call.args.iter().map(|arg| self.walk(&arg.nodes)).collect()
    }

    /// The block's content as its macro takes it: as it was written when the
    /// macro resolves its own, and otherwise resolved and trimmed unless the
    /// `#` flag asked for the whitespace to stay.
    fn content_of(&mut self, block: &Block, preserve: bool, delayed: bool) -> String {
        if delayed {
            return self.text[block.span.clone()].to_owned();
        }
        let content = self.walk(block.content);
        if preserve {
            content
        } else {
            trim_block(&content)
        }
    }

    fn offset_of(&self, at: usize) -> usize {
        self.base + self.text[..at].encode_utf16().count()
    }

    /// The call as it stands in the text, except that the macros nested in its
    /// arguments are resolved. SillyTavern keeps an unknown or failing call this
    /// way, so `{{unknown::{{user}}}}` becomes `{{unknown::Ada}}`. A block it
    /// could not take keeps every character it was written with.
    fn as_written(&self, call: &Call, block: Option<&Block>, args: &[String]) -> String {
        let mut out = self.in_braces(call, args);
        if let Some(block) = block {
            out.push_str(&self.text[block.span.clone()]);
            out.push_str(&self.text[block.closing.clone()]);
        }
        out
    }

    /// A call another phase resolves, kept as it stands with whatever this pass
    /// could already resolve inside it.
    fn deferred(&mut self, call: &Call, block: Option<&Block>) -> String {
        let args = self.arguments(call);
        let mut out = self.in_braces(call, &args);
        if let Some(block) = block {
            let content = self.walk(block.content);
            out.push_str(&content);
            out.push_str(&self.text[block.closing.clone()]);
        }
        out
    }

    fn in_braces(&self, call: &Call, args: &[String]) -> String {
        let mut out = String::from("{{");
        let mut cursor = call.inner.start;
        for (arg, value) in call.args.iter().zip(args) {
            out.push_str(&self.text[cursor..arg.span.start]);
            out.push_str(value);
            cursor = arg.span.end;
        }
        out.push_str(&self.text[cursor..call.inner.end]);
        out.push_str("}}");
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
    registry::find(&call.name).is_some_and(|found| found.def.accepts_block(call.args.len()))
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
