use std::cell::Cell;

use super::context::Context;
use super::context::variables::Variables;
use super::{chance, clock};
use crate::prompt::template::instruct::Instruct;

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

/// What arguments a macro takes beyond [`Def::min_args`].
#[derive(Clone, Copy)]
pub(super) enum Args {
    /// One entry per argument, in order, so its length is the maximum.
    Fixed(&'static [ArgType]),
    /// Any number of text arguments, which is SillyTavern's `list` option.
    List,
}

impl Args {
    fn fit(self, args: &[String]) -> bool {
        match self {
            Self::Fixed(kinds) => {
                args.len() <= kinds.len()
                    && args.iter().zip(kinds).all(|(arg, kind)| kind.fits(arg))
            }
            Self::List => true,
        }
    }

    fn room_for(self, count: usize) -> bool {
        match self {
            Self::Fixed(kinds) => count <= kinds.len(),
            Self::List => true,
        }
    }
}

/// One macro call, with its arguments already resolved.
pub(super) struct Lookup<'a> {
    pub(super) args: &'a [String],
    pub(super) context: &'a Context,
    /// The variables the call may read and write, which the caller keeps
    /// across the texts of one prompt.
    pub(super) variables: &'a mut Variables,
    /// Whether the call came from a `{{name}}...{{/name}}` pair.
    pub(super) scoped: bool,
    /// Whether `{{original}}` has already been used in this run.
    pub(super) original_used: &'a Cell<bool>,
    /// Where the call's `{{` stands in the text the engine is working on,
    /// counted in UTF-16 code units as JavaScript counts a string. `{{pick}}`
    /// seeds on it, so two calls on the same list disagree.
    pub(super) offset: usize,
    /// The hash of the text the engine was handed, which `{{pick}}` also seeds
    /// on, so a pick holds while the prompt around it does not change.
    pub(super) content: f64,
    /// How many values `{{random}}` and `{{roll}}` have drawn in this run.
    pub(super) drawn: &'a Cell<u64>,
}

impl<'a> Lookup<'a> {
    pub(super) fn arg(&self, index: usize) -> &'a str {
        self.args.get(index).map_or("", String::as_str)
    }

    fn stream(&self) -> chance::Stream<'_> {
        chance::Stream {
            seed: self.context.random_seed,
            drawn: self.drawn,
        }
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
    pub(super) args: Args,
    pub(super) look_up: fn(&mut Lookup) -> Option<String>,
}

impl Def {
    /// Whether this many arguments, of these shapes, are allowed.
    pub(super) fn accepts(&self, args: &[String]) -> bool {
        args.len() >= self.min_args && self.args.fit(args)
    }

    /// Whether a `{{name}}...{{/name}}` pair may hand its content to this macro
    /// as one more argument, given how many it already has.
    pub(super) fn accepts_block(&self, arg_count: usize) -> bool {
        let with_block = arg_count + 1;
        with_block >= self.min_args && self.args.room_for(with_block)
    }
}

/// The macro whose name matches, ignoring case, or `None` for an unknown name.
///
/// The variable family keeps its table beside the stores it writes, in
/// [`super::context::variables`], so both tables are looked through here.
pub(super) fn find(name: &str) -> Option<&'static Def> {
    DEFS.iter()
        .chain(super::context::variables::DEFS)
        .find(|def| {
            def.names
                .iter()
                .any(|known| known.eq_ignore_ascii_case(name))
        })
}

/// How many newlines `{{newline::n}}` will write at most. SillyTavern stops at
/// the browser's string limit and leaves the call in the text; stopping far
/// earlier keeps a prompt from asking the server for gigabytes.
const MAX_NEWLINES: usize = 1 << 16;

const NONE: Args = Args::Fixed(&[]);
const TEXT: Args = Args::Fixed(&[ArgType::Text]);
const TWO_TEXTS: Args = Args::Fixed(&[ArgType::Text, ArgType::Text]);
const INTEGER: Args = Args::Fixed(&[ArgType::Integer]);

/// SillyTavern 1.19.0's registrations, from
/// `public/scripts/macros/definitions/{env,chat,core,time,instruct}-macros.js`.
///
/// The instruct family spells two of its names differently in the deprecated
/// `getInstructMacros` of `public/scripts/instruct-mode.js`
/// (`instructFirstOutput`, `instructLastOutput`); these follow the registry the
/// live engine reads. `{{systemPrompt}}` is left out because it picks between
/// the system prompt and the card's, which is a setting taverne does not hold
/// yet.
///
/// Four entries differ from those files. `charJailbreak` is an alias of
/// `charInstruction`, the name the older engine used for the same field.
/// `mesExamples` returns what `mesExamplesRaw` returns, because the formatting
/// SillyTavern adds there belongs to the prompt builder, which knows whether
/// instruct mode is on. `{{random}}` and `{{roll}}` draw on a seed the context
/// carries rather than on the browser's entropy pool, so a prompt can be run
/// twice. And `{{datetimeformat}}` reads the moment.js format tokens
/// [`clock`] lists rather than all of them.
const DEFS: &[Def] = &[
    Def {
        names: &["user"],
        min_args: 0,
        args: NONE,
        look_up: |call| Some(call.context.user.clone()),
    },
    Def {
        names: &["char"],
        min_args: 0,
        args: NONE,
        look_up: |call| Some(call.context.char.clone()),
    },
    Def {
        names: &["group", "charIfNotGroup"],
        min_args: 0,
        args: NONE,
        look_up: |call| Some(call.context.group.clone()),
    },
    Def {
        names: &["charDescription", "description"],
        min_args: 0,
        args: NONE,
        look_up: |call| Some(call.context.description.clone()),
    },
    Def {
        names: &["charPersonality", "personality"],
        min_args: 0,
        args: NONE,
        look_up: |call| Some(call.context.personality.clone()),
    },
    Def {
        names: &["charScenario", "scenario"],
        min_args: 0,
        args: NONE,
        look_up: |call| Some(call.context.scenario.clone()),
    },
    Def {
        names: &["persona"],
        min_args: 0,
        args: NONE,
        look_up: |call| Some(call.context.persona.clone()),
    },
    Def {
        names: &["mesExamples", "mesExamplesRaw"],
        min_args: 0,
        args: NONE,
        look_up: |call| Some(call.context.mes_examples.clone()),
    },
    Def {
        names: &["charPrompt"],
        min_args: 0,
        args: NONE,
        look_up: |call| Some(call.context.char_prompt.clone()),
    },
    Def {
        names: &["charInstruction", "charJailbreak"],
        min_args: 0,
        args: NONE,
        look_up: |call| Some(call.context.char_instruction.clone()),
    },
    Def {
        names: &["charVersion", "version", "char_version"],
        min_args: 0,
        args: NONE,
        look_up: |call| Some(call.context.char_version.clone()),
    },
    Def {
        names: &["model"],
        min_args: 0,
        args: NONE,
        look_up: |call| Some(call.context.model.clone()),
    },
    Def {
        names: &["input"],
        min_args: 0,
        args: NONE,
        look_up: |call| Some(call.context.input.clone()),
    },
    Def {
        names: &["original"],
        min_args: 0,
        args: NONE,
        look_up: original,
    },
    Def {
        names: &["noop"],
        min_args: 0,
        args: NONE,
        look_up: |_| Some(String::new()),
    },
    Def {
        names: &["newline"],
        min_args: 0,
        args: INTEGER,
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
        args: NONE,
        look_up: |call| Some(call.context.last_message()),
    },
    Def {
        names: &["lastMessageId"],
        min_args: 0,
        args: NONE,
        look_up: |call| Some(call.context.last_message_id()),
    },
    Def {
        names: &["lastUserMessage"],
        min_args: 0,
        args: NONE,
        look_up: |call| Some(call.context.last_user_message()),
    },
    Def {
        names: &["lastCharMessage"],
        min_args: 0,
        args: NONE,
        look_up: |call| Some(call.context.last_char_message()),
    },
    Def {
        names: &["firstIncludedMessageId"],
        min_args: 0,
        args: NONE,
        look_up: |call| Some(call.context.first_included_id()),
    },
    Def {
        names: &["lastSwipeId"],
        min_args: 0,
        args: NONE,
        look_up: |call| Some(call.context.last_swipe_id()),
    },
    Def {
        names: &["currentSwipeId"],
        min_args: 0,
        args: NONE,
        look_up: |call| Some(call.context.current_swipe_id()),
    },
    Def {
        names: &["allChatRange"],
        min_args: 0,
        args: NONE,
        look_up: |call| Some(call.context.all_chat_range()),
    },
    Def {
        names: &["random"],
        min_args: 0,
        args: Args::List,
        look_up: random,
    },
    Def {
        names: &["pick"],
        min_args: 0,
        args: Args::List,
        look_up: pick,
    },
    Def {
        names: &["roll"],
        min_args: 1,
        args: TEXT,
        look_up: roll,
    },
    Def {
        names: &["time"],
        min_args: 0,
        args: TEXT,
        look_up: time,
    },
    Def {
        names: &["date"],
        min_args: 0,
        args: NONE,
        look_up: |call| Some(clock::write(call.context.clock, "LL")),
    },
    Def {
        names: &["weekday"],
        min_args: 0,
        args: NONE,
        look_up: |call| Some(clock::write(call.context.clock, "dddd")),
    },
    Def {
        names: &["isotime"],
        min_args: 0,
        args: NONE,
        look_up: |call| Some(clock::write(call.context.clock, "HH:mm")),
    },
    Def {
        names: &["isodate"],
        min_args: 0,
        args: NONE,
        look_up: |call| Some(clock::write(call.context.clock, "YYYY-MM-DD")),
    },
    Def {
        names: &["datetimeformat"],
        min_args: 1,
        args: TEXT,
        look_up: |call| Some(clock::write(call.context.clock, call.arg(0))),
    },
    Def {
        names: &["timeDiff"],
        min_args: 2,
        args: TWO_TEXTS,
        look_up: time_diff,
    },
    Def {
        names: &["idleDuration", "idle_duration"],
        min_args: 0,
        args: NONE,
        look_up: idle_duration,
    },
    Def {
        names: &["instructUserPrefix", "instructInput"],
        min_args: 0,
        args: NONE,
        look_up: |call| sequence(call, |it| &it.input_sequence),
    },
    Def {
        names: &["instructUserSuffix"],
        min_args: 0,
        args: NONE,
        look_up: |call| sequence(call, |it| &it.input_suffix),
    },
    Def {
        names: &["instructAssistantPrefix", "instructOutput"],
        min_args: 0,
        args: NONE,
        look_up: |call| sequence(call, |it| &it.output_sequence),
    },
    Def {
        names: &["instructAssistantSuffix", "instructSeparator"],
        min_args: 0,
        args: NONE,
        look_up: |call| sequence(call, |it| &it.output_suffix),
    },
    Def {
        names: &["chatStart"],
        min_args: 0,
        args: NONE,
        look_up: |call| Some(call.context.chat_start.clone()),
    },
    Def {
        names: &["exampleSeparator", "chatSeparator"],
        min_args: 0,
        args: NONE,
        look_up: |call| Some(call.context.example_separator.clone()),
    },
    Def {
        names: &["instructSystemPrefix"],
        min_args: 0,
        args: NONE,
        look_up: |call| sequence(call, |it| &it.system_sequence),
    },
    Def {
        names: &["instructSystemSuffix"],
        min_args: 0,
        args: NONE,
        look_up: |call| sequence(call, |it| &it.system_suffix),
    },
    Def {
        names: &["instructSystemInstructionPrefix"],
        min_args: 0,
        args: NONE,
        look_up: |call| sequence(call, |it| &it.last_system_sequence),
    },
    Def {
        names: &["instructFirstUserPrefix", "instructFirstInput"],
        min_args: 0,
        args: NONE,
        look_up: |call| {
            sequence(call, |it| {
                or_else(&it.first_input_sequence, &it.input_sequence)
            })
        },
    },
    Def {
        names: &["instructLastUserPrefix", "instructLastInput"],
        min_args: 0,
        args: NONE,
        look_up: |call| {
            sequence(call, |it| {
                or_else(&it.last_input_sequence, &it.input_sequence)
            })
        },
    },
    Def {
        names: &["instructFirstAssistantPrefix", "instructFirstOutputPrefix"],
        min_args: 0,
        args: NONE,
        look_up: |call| {
            sequence(call, |it| {
                or_else(&it.first_output_sequence, &it.output_sequence)
            })
        },
    },
    Def {
        names: &["instructLastAssistantPrefix", "instructLastOutputPrefix"],
        min_args: 0,
        args: NONE,
        look_up: |call| {
            sequence(call, |it| {
                or_else(&it.last_output_sequence, &it.output_sequence)
            })
        },
    },
    Def {
        names: &["instructStoryStringPrefix"],
        min_args: 0,
        args: NONE,
        look_up: |call| sequence(call, |it| &it.story_string_prefix),
    },
    Def {
        names: &["instructStoryStringSuffix"],
        min_args: 0,
        args: NONE,
        look_up: |call| sequence(call, |it| &it.story_string_suffix),
    },
    Def {
        names: &["instructStop"],
        min_args: 0,
        args: NONE,
        look_up: |call| sequence(call, |it| &it.stop_sequence),
    },
    Def {
        names: &["instructUserFiller"],
        min_args: 0,
        args: NONE,
        look_up: |call| sequence(call, |it| &it.user_alignment_message),
    },
    Def {
        names: &[
            "defaultSystemPrompt",
            "instructSystem",
            "instructSystemPrompt",
        ],
        min_args: 0,
        args: NONE,
        look_up: |call| Some(call.context.system_prompt.clone().unwrap_or_default()),
    },
];

/// One sequence of the instruct template, empty when instruct mode is off.
fn sequence(call: &Lookup, read: fn(&Instruct) -> &str) -> Option<String> {
    Some(
        call.context
            .instruct
            .as_ref()
            .map_or_else(String::new, |template| read(template).to_owned()),
    )
}

fn or_else<'a>(value: &'a str, fallback: &'a str) -> &'a str {
    if value.is_empty() { fallback } else { value }
}

fn original(call: &mut Lookup) -> Option<String> {
    let value = call.context.original.as_ref()?;
    if call.original_used.replace(true) {
        return Some(String::new());
    }
    Some(value.clone())
}

fn newline(call: &mut Lookup) -> Option<String> {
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
fn trim(call: &mut Lookup) -> Option<String> {
    if call.scoped {
        return Some(call.arg(0).to_owned());
    }
    Some("{{trim}}".to_owned())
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

/// `{{roll::3d6+4}}`. A formula droll would refuse leaves the call empty, which
/// is what SillyTavern writes after logging the warning.
fn roll(call: &mut Lookup) -> Option<String> {
    let Some(dice) = chance::Dice::parse(call.arg(0)) else {
        return Some(String::new());
    };
    Some(dice.roll(&call.stream()).to_string())
}

/// `{{time}}` and `{{time::UTC+2}}`. An offset the macro cannot read leaves the
/// clock where it is, as SillyTavern's own pattern does.
fn time(call: &mut Lookup) -> Option<String> {
    let clock = clock::utc_offset(call.arg(0)).map_or(call.context.clock, |offset| {
        clock::at(call.context.clock, offset)
    });
    Some(clock::write(clock, "LT"))
}

/// `{{timeDiff::left::right}}`, in either order, which is why the words carry
/// `in` or `ago` rather than a sign.
fn time_diff(call: &mut Lookup) -> Option<String> {
    let clock = call.context.clock;
    let left = clock::instant(call.arg(0), clock);
    let right = clock::instant(call.arg(1), clock);
    let Some((left, right)) = left.zip(right) else {
        return Some(clock::INVALID.to_owned());
    };
    Some(clock::span(left - right, true))
}

/// `{{idle_duration}}`: how long the persona had been quiet when it last wrote.
fn idle_duration(call: &mut Lookup) -> Option<String> {
    let Some(sent) = call.context.idle_since() else {
        return Some("just now".to_owned());
    };
    Some(clock::span(call.context.clock.now - sent, false))
}
