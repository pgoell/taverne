use std::cell::Cell;

use super::context::Context;

/// What an argument has to look like for the macro to run.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ArgType {
    Text,
    Integer,
}

impl ArgType {
    fn fits(self, value: &str) -> bool {
        match self {
            Self::Text => true,
            Self::Integer => {
                let digits = value.trim().strip_prefix('-').unwrap_or(value.trim());
                !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
            }
        }
    }
}

/// One macro call, with its arguments already resolved.
pub(super) struct Lookup<'a> {
    pub(super) args: &'a [String],
    pub(super) context: &'a Context,
    /// Whether the call came from a `{{name}}...{{/name}}` pair.
    pub(super) scoped: bool,
    /// Whether `{{original}}` has already been used in this run.
    pub(super) original_used: &'a Cell<bool>,
}

impl Lookup<'_> {
    fn arg(&self, index: usize) -> &str {
        self.args.get(index).map_or("", String::as_str)
    }
}

/// One macro: every name it answers to, how many arguments it takes, what those
/// arguments have to look like, and the value it reads.
///
/// A new macro is one more entry in [`DEFS`]. `look_up` returning `None` stands
/// for the errors SillyTavern logs and recovers from by leaving the call in the
/// text.
pub(super) struct Def {
    /// The primary name first, then its aliases.
    pub(super) names: &'static [&'static str],
    pub(super) min_args: usize,
    /// One entry per argument the macro accepts, so its length is the maximum.
    pub(super) args: &'static [ArgType],
    pub(super) look_up: fn(&Lookup) -> Option<String>,
}

impl Def {
    /// Whether this many arguments, of these shapes, are allowed.
    pub(super) fn accepts(&self, args: &[String]) -> bool {
        args.len() >= self.min_args
            && args.len() <= self.args.len()
            && args.iter().zip(self.args).all(|(arg, kind)| kind.fits(arg))
    }

    /// Whether a `{{name}}...{{/name}}` pair may hand its content to this macro
    /// as one more argument, given how many it already has.
    pub(super) fn accepts_block(&self, arg_count: usize) -> bool {
        let with_block = arg_count + 1;
        with_block >= self.min_args && with_block <= self.args.len()
    }
}

/// The macro whose name matches, ignoring case, or `None` for an unknown name.
pub(super) fn find(name: &str) -> Option<&'static Def> {
    DEFS.iter().find(|def| {
        def.names
            .iter()
            .any(|known| known.eq_ignore_ascii_case(name))
    })
}

/// How many newlines `{{newline::n}}` will write at most. SillyTavern stops at
/// the browser's string limit and leaves the call in the text; stopping far
/// earlier keeps a prompt from asking the server for gigabytes.
const MAX_NEWLINES: usize = 1 << 16;

const TEXT: &[ArgType] = &[ArgType::Text];

/// SillyTavern 1.19.0's registrations for the macros that only read a value,
/// from `public/scripts/macros/definitions/{env,chat,core}-macros.js`.
///
/// Two names differ from that file. `charJailbreak` is an alias of
/// `charInstruction`, the name the older engine used for the same field. And
/// `mesExamples` returns what `mesExamplesRaw` returns, because the formatting
/// SillyTavern adds there belongs to the prompt builder, which knows whether
/// instruct mode is on.
const DEFS: &[Def] = &[
    Def {
        names: &["user"],
        min_args: 0,
        args: &[],
        look_up: |call| Some(call.context.user.clone()),
    },
    Def {
        names: &["char"],
        min_args: 0,
        args: &[],
        look_up: |call| Some(call.context.char.clone()),
    },
    Def {
        names: &["group", "charIfNotGroup"],
        min_args: 0,
        args: &[],
        look_up: |call| Some(call.context.group.clone()),
    },
    Def {
        names: &["charDescription", "description"],
        min_args: 0,
        args: &[],
        look_up: |call| Some(call.context.description.clone()),
    },
    Def {
        names: &["charPersonality", "personality"],
        min_args: 0,
        args: &[],
        look_up: |call| Some(call.context.personality.clone()),
    },
    Def {
        names: &["charScenario", "scenario"],
        min_args: 0,
        args: &[],
        look_up: |call| Some(call.context.scenario.clone()),
    },
    Def {
        names: &["persona"],
        min_args: 0,
        args: &[],
        look_up: |call| Some(call.context.persona.clone()),
    },
    Def {
        names: &["mesExamples", "mesExamplesRaw"],
        min_args: 0,
        args: &[],
        look_up: |call| Some(call.context.mes_examples.clone()),
    },
    Def {
        names: &["charPrompt"],
        min_args: 0,
        args: &[],
        look_up: |call| Some(call.context.char_prompt.clone()),
    },
    Def {
        names: &["charInstruction", "charJailbreak"],
        min_args: 0,
        args: &[],
        look_up: |call| Some(call.context.char_instruction.clone()),
    },
    Def {
        names: &["charVersion", "version", "char_version"],
        min_args: 0,
        args: &[],
        look_up: |call| Some(call.context.char_version.clone()),
    },
    Def {
        names: &["model"],
        min_args: 0,
        args: &[],
        look_up: |call| Some(call.context.model.clone()),
    },
    Def {
        names: &["input"],
        min_args: 0,
        args: &[],
        look_up: |call| Some(call.context.input.clone()),
    },
    Def {
        names: &["original"],
        min_args: 0,
        args: &[],
        look_up: original,
    },
    Def {
        names: &["noop"],
        min_args: 0,
        args: &[],
        look_up: |_| Some(String::new()),
    },
    Def {
        names: &["newline"],
        min_args: 0,
        args: &[ArgType::Integer],
        look_up: newline,
    },
    Def {
        names: &["trim"],
        min_args: 0,
        args: TEXT,
        look_up: trim,
    },
    Def {
        names: &[super::parse::COMMENT, "comment"],
        min_args: 1,
        args: TEXT,
        look_up: |_| Some(String::new()),
    },
    Def {
        names: &["lastMessage"],
        min_args: 0,
        args: &[],
        look_up: |call| Some(call.context.last_message()),
    },
    Def {
        names: &["lastMessageId"],
        min_args: 0,
        args: &[],
        look_up: |call| Some(call.context.last_message_id()),
    },
    Def {
        names: &["lastUserMessage"],
        min_args: 0,
        args: &[],
        look_up: |call| Some(call.context.last_user_message()),
    },
    Def {
        names: &["lastCharMessage"],
        min_args: 0,
        args: &[],
        look_up: |call| Some(call.context.last_char_message()),
    },
    Def {
        names: &["firstIncludedMessageId"],
        min_args: 0,
        args: &[],
        look_up: |call| Some(call.context.first_included_id()),
    },
    Def {
        names: &["lastSwipeId"],
        min_args: 0,
        args: &[],
        look_up: |call| Some(call.context.last_swipe_id()),
    },
    Def {
        names: &["currentSwipeId"],
        min_args: 0,
        args: &[],
        look_up: |call| Some(call.context.current_swipe_id()),
    },
    Def {
        names: &["allChatRange"],
        min_args: 0,
        args: &[],
        look_up: |call| Some(call.context.all_chat_range()),
    },
];

fn original(call: &Lookup) -> Option<String> {
    let value = call.context.original.as_ref()?;
    if call.original_used.replace(true) {
        return Some(String::new());
    }
    Some(value.clone())
}

fn newline(call: &Lookup) -> Option<String> {
    let count = match call.args.first() {
        None => 1,
        Some(arg) => arg.trim().parse::<usize>().ok()?,
    };
    if count > MAX_NEWLINES {
        return None;
    }
    Some("\n".repeat(count))
}

/// Outside a block this writes its own call back, for the post-processing step
/// that eats it together with the newlines around it. Inside one it returns the
/// content, which the engine has already trimmed.
fn trim(call: &Lookup) -> Option<String> {
    if call.scoped {
        return Some(call.arg(0).to_owned());
    }
    Some("{{trim}}".to_owned())
}
