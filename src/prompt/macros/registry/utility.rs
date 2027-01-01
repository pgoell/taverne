use std::ops::Range;

use super::super::parse::{self, Node};
use super::{Args, Def, ELSE_MARKER, INTEGER, Lookup, TEXT, TWO_TEXTS, chance};

/// How many characters `{{newline::n}}` and `{{space::n}}` will write at most.
/// SillyTavern stops at the browser's string limit and leaves the call in the
/// text; stopping far earlier keeps a prompt from asking the server for
/// gigabytes.
const MAX_REPEATS: usize = 1 << 16;

/// The name `{{if}}` answers to, which the else-splitting counts pairs of.
const CONDITIONAL: &str = "if";

/// `{{if}}` and `{{else}}`.
pub(super) const CONTROL: &[Def] = &[
    Def {
        names: &[CONDITIONAL],
        min_args: 2,
        args: TWO_TEXTS,
        delayed: true,
        look_up: conditional,
    },
    Def {
        names: &["else"],
        look_up: |_| Some(ELSE_MARKER.to_owned()),
        ..Def::PLAIN
    },
];

/// `{{roll}}`.
pub(super) const ROLL: &[Def] = &[Def {
    names: &["roll"],
    min_args: 1,
    args: TEXT,
    look_up: roll,
    ..Def::PLAIN
}];

/// The macros that write characters of their own, or nothing at all.
pub(super) const UTILITY: &[Def] = &[
    Def {
        names: &["space"],
        args: INTEGER,
        look_up: |call| repeated(call, ' '),
        ..Def::PLAIN
    },
    Def {
        names: &["newline"],
        args: INTEGER,
        look_up: |call| repeated(call, '\n'),
        ..Def::PLAIN
    },
    Def {
        names: &["noop"],
        look_up: |_| Some(String::new()),
        ..Def::PLAIN
    },
    Def {
        names: &["trim"],
        args: TEXT,
        look_up: trim,
        ..Def::PLAIN
    },
    Def {
        names: &["input"],
        look_up: |call| Some(call.context.input.clone()),
        ..Def::PLAIN
    },
];

/// What the legacy engine ran once it had substituted its env object.
pub(super) const POST: &[Def] = &[
    Def {
        names: &["reverse"],
        min_args: 1,
        args: TEXT,
        look_up: |call| Some(call.arg(0).chars().rev().collect()),
        ..Def::PLAIN
    },
    Def {
        names: &[parse::COMMENT, "comment"],
        min_args: 1,
        args: TEXT,
        look_up: |_| Some(String::new()),
        ..Def::PLAIN
    },
    Def {
        names: &["banned"],
        min_args: 1,
        args: TEXT,
        look_up: |_| Some(String::new()),
        ..Def::PLAIN
    },
    Def {
        names: &["outlet"],
        min_args: 1,
        args: TEXT,
        look_up: outlet,
        ..Def::PLAIN
    },
    Def {
        names: &["maxPrompt", "maxPromptTokens"],
        look_up: |call| Some(call.context.max_prompt.to_string()),
        ..Def::PLAIN
    },
    Def {
        names: &["maxContext", "maxContextTokens"],
        look_up: |call| Some(call.context.max_context.to_string()),
        ..Def::PLAIN
    },
    Def {
        names: &["maxResponse", "maxResponseTokens"],
        look_up: |call| Some(call.context.max_response.to_string()),
        ..Def::PLAIN
    },
];

/// `{{random}}` and `{{pick}}`, the legacy engine's last two passes.
pub(super) const CHANCE: &[Def] = &[
    Def {
        names: &["random"],
        args: Args::List,
        look_up: random,
        ..Def::PLAIN
    },
    Def {
        names: &["pick"],
        args: Args::List,
        look_up: pick,
        ..Def::PLAIN
    },
];

/// `{{newline::n}}` and `{{space::n}}`, one character by default.
fn repeated(call: &mut Lookup, character: char) -> Option<String> {
    let count = match call.args.first() {
        None => 1,
        Some(arg) => arg.trim().parse::<usize>().ok()?,
    };
    if count > MAX_REPEATS {
        return None;
    }
    Some(character.to_string().repeat(count))
}

/// Outside a block this writes its own call back, for the post-processing step
/// that eats it together with the newlines around it. Inside one it returns the
/// content, which the engine has already trimmed.
fn trim(call: &mut Lookup) -> Option<String> {
    if call.scoped {
        return Some(call.arg(0).to_owned());
    }
    Some("{{trim}}".to_owned())
}

/// `{{roll::3d6+4}}`. A formula droll would refuse leaves the call empty, which
/// is what SillyTavern writes after logging the warning.
fn roll(call: &mut Lookup) -> Option<String> {
    let Some(dice) = chance::Dice::parse(call.arg(0)) else {
        return Some(String::new());
    };
    Some(dice.roll(&call.stream()).to_string())
}

/// `{{random::a::b}}`, which draws again on every run.
fn random(call: &mut Lookup) -> Option<String> {
    let list = chance::list(call.args);
    Some(chance::random(&list, &call.stream()).to_owned())
}

/// `{{pick::a::b}}`, which holds its answer for one chat, one text and one
/// place in that text.
fn pick(call: &mut Lookup) -> Option<String> {
    let list = chance::list(call.args);
    let seed = chance::pick_seed(
        &call.context.chat_id,
        call.content,
        call.offset,
        call.context.pick_reroll_seed,
    );
    Some(chance::pick(&list, &seed).to_owned())
}

/// `{{outlet::key}}`: the world info outlet prompt the prompt builder put under
/// that key.
fn outlet(call: &mut Lookup) -> Option<String> {
    let key = call.arg(0);
    if key.is_empty() {
        return Some(String::new());
    }
    Some(call.context.outlets.get(key).cloned().unwrap_or_default())
}

/// `{{if condition}}then{{else}}other{{/if}}`, and the inline
/// `{{if condition::then}}`.
///
/// The condition is resolved first and only the branch it chooses is resolved
/// after it, so a `{{setvar}}` in the branch that loses never runs. A condition
/// is false when it comes out empty or reads as `off`, `false` or `0`, and a
/// leading `!` turns that around. A condition that names a macro taking no
/// argument, or a variable as `.name` or `$name`, is read through it first.
///
/// The `{{else}}` that belongs to this call is found by name, ignoring case as
/// every other name here is matched, where SillyTavern compares it as written.
fn conditional(call: &mut Lookup) -> Option<String> {
    let at = call.offset;
    let (raw_condition, raw_content) = (call.arg(0), call.arg(1));
    let (inverted, written) = match raw_condition.trim_start().strip_prefix('!') {
        Some(rest) => (true, rest.trim_start()),
        None => (false, raw_condition),
    };
    let condition = read_condition(call, written, at);
    let mut false_branch = condition.is_empty() || is_false(&condition);
    if inverted {
        false_branch = !false_branch;
    }
    let branch = match else_at(raw_content) {
        None if false_branch => return Some(String::new()),
        None => raw_content,
        Some(split) if false_branch => &raw_content[split.end..],
        Some(split) => &raw_content[..split.start],
    };
    let kept = call.engine.resolve(branch, at);
    if call.preserve_whitespace {
        return Some(kept);
    }
    Some(call.engine.trim_content(&kept))
}

/// The condition's value: what a variable shorthand or the name of a macro that
/// takes no argument reads, and the text with its own macros resolved
/// otherwise. Only the condition as written is read as a name, so a variable
/// whose value looks like one stays a value.
fn read_condition(call: &mut Lookup, written: &str, at: usize) -> String {
    let named = written.trim();
    if let Some((family, name)) = shorthand(named) {
        return call
            .engine
            .resolve(&format!("{{{{{family}::{name}}}}}"), at);
    }
    if super::find(named).is_some_and(|found| found.def.min_args == 0) {
        return call.engine.resolve(&format!("{{{{{named}}}}}"), at);
    }
    call.engine.resolve(written, at)
}

/// The macro and the variable name a `.name` or `$name` shorthand stands for
/// (`MACRO_VARIABLE_SHORTHAND_PATTERN` of `MacroLexer.js`).
fn shorthand(value: &str) -> Option<(&'static str, &str)> {
    let family = match value.chars().next()? {
        '.' => "getvar",
        '$' => "getglobalvar",
        _ => return None,
    };
    let name = &value[1..];
    let word = |ch: char| ch.is_ascii_alphanumeric() || ch == '_';
    if !name.starts_with(|ch: char| ch.is_ascii_alphabetic()) {
        return None;
    }
    if !name.chars().all(|ch| word(ch) || ch == '-') {
        return None;
    }
    if name.len() > 1 && !name.ends_with(word) {
        return None;
    }
    Some((family, name))
}

/// JavaScript's `isFalseBoolean`.
fn is_false(value: &str) -> bool {
    let trimmed = value.trim().to_ascii_lowercase();
    matches!(trimmed.as_str(), "off" | "false" | "0")
}

/// Where the `{{else}}` that belongs to this `{{if}}` stands in its content,
/// counting the `{{if}}...{{/if}}` pairs in between. Only an `{{if}}` carrying
/// its condition alone opens a pair, because one that carries its content as a
/// second argument needs no closing tag.
fn else_at(content: &str) -> Option<Range<usize>> {
    let mut depth = 0usize;
    for node in parse::parse(content) {
        let Node::Call(call) = node else { continue };
        if call.name.eq_ignore_ascii_case(CONDITIONAL) {
            if call.closing {
                depth = depth.saturating_sub(1);
            } else if call.args.len() == 1 {
                depth += 1;
            }
        } else if depth == 0 && call.name.eq_ignore_ascii_case("else") {
            return Some(call.span);
        }
    }
    None
}
