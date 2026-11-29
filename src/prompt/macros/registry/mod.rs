/// `env-macros.js`: the names, the character card's fields and the device.
mod card;
/// `chat-macros.js` and `state-macros.js`: the chat and the running program.
mod chat;
/// `instruct-macros.js` and the prompt text the rest of SillyTavern registers.
mod prompts;
/// `time-macros.js`: the clock.
mod time;
/// `core-macros.js`: text, control flow, limits and the draws.
mod utility;

use std::cell::Cell;

use super::chance;
use super::context::Context;
use super::context::variables::{self, Variables};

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

/// Where a macro stood in the order the engine before SillyTavern 1.19.0
/// resolved in, which is the order [`Rules::Legacy`] follows.
///
/// That engine held one regular expression per macro and ran each over the
/// whole text in turn (`evaluateMacros` of `public/scripts/macros.js`), so the
/// place a call stood in the text decided nothing and a later phase read what
/// an earlier one had written.
///
/// [`Rules::Legacy`]: super::context::Rules::Legacy
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Phase {
    /// `{{if}}` and `{{else}}`, which the legacy engine never had. They choose
    /// text rather than answer a value, so they go first, and the condition
    /// and the branch that survives each run through every phase below, within
    /// their own text.
    Control,
    /// `{{roll}}`, the legacy engine's first pass.
    Roll,
    /// The instruct, system prompt and context template sequences, which the
    /// legacy engine took from `getInstructMacros`.
    Template,
    /// The variable macros that store a value.
    Set,
    /// The variable macros that add to a value.
    Add,
    /// The variable macros that count up.
    Increment,
    /// The variable macros that count down.
    Decrement,
    /// The variable macros that read a value.
    Read,
    /// `{{newline}}`, `{{noop}}`, `{{trim}}`, `{{input}}` and the `{{space}}`
    /// the legacy engine did not have.
    Utility,
    /// The names the legacy engine's env object carried, and the names the rest
    /// of SillyTavern registered into it.
    Env,
    /// What the legacy engine ran once the env object was substituted.
    Post,
    /// `{{random}}` and `{{pick}}`, the legacy engine's last two passes.
    Chance,
}

impl Phase {
    /// Every phase, in the order the legacy engine ran them.
    pub(super) const ORDER: &'static [Self] = &[
        Self::Control,
        Self::Roll,
        Self::Template,
        Self::Set,
        Self::Add,
        Self::Increment,
        Self::Decrement,
        Self::Read,
        Self::Utility,
        Self::Env,
        Self::Post,
        Self::Chance,
    ];
}

/// What the engine lends a macro that needs more than the values it reads.
pub(super) trait Engine {
    /// Resolves the macros in a text the macro was handed as it was written,
    /// under the rules of the run: in one pass for the current engine, or
    /// phase by phase within that text for [`Rules::Legacy`].
    ///
    /// [`Rules::Legacy`]: super::context::Rules::Legacy `at` is the place
    /// `{{pick}}` seeds on, which is the offset of the call that asks.
    fn resolve(&mut self, text: &str, at: usize) -> String;
    /// Trims a text the way the engine trims a block's content when it trims
    /// one itself (`trimContent` of `MacroRegistry.js`).
    fn trim_content(&self, text: &str) -> String;
    /// The two stores the `{{setvar}}` family reads and writes.
    fn variables(&mut self) -> &mut Variables;
}

/// One macro call, with its arguments already resolved unless [`Def::delayed`]
/// says the macro resolves its own.
pub(super) struct Lookup<'a> {
    pub(super) args: &'a [String],
    pub(super) context: &'a Context,
    /// Whether the call came from a `{{name}}...{{/name}}` pair.
    pub(super) scoped: bool,
    /// Whether the `#` flag asked for the block's content to keep its
    /// whitespace. Only a macro that trims its own content reads this.
    pub(super) preserve_whitespace: bool,
    /// Whether `{{original}}` has already been used in this run.
    pub(super) original_used: &'a Cell<bool>,
    /// Where the call's `{{` stands in the text the engine was handed, counted
    /// in UTF-16 code units as JavaScript counts a string. `{{pick}}` seeds on
    /// it, so two calls on the same list disagree.
    pub(super) offset: usize,
    /// The hash of the text the engine was handed, which `{{pick}}` also seeds
    /// on, so a pick holds while the prompt around it does not change.
    pub(super) content: f64,
    /// How many values `{{random}}` and `{{roll}}` have drawn in this run.
    pub(super) drawn: &'a Cell<u64>,
    pub(super) engine: &'a mut dyn Engine,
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
/// A new macro is one more entry in one of the tables [`TABLES`] lists.
/// `look_up` returning `None` stands for the errors SillyTavern logs and
/// recovers from by leaving the call in the text.
pub(super) struct Def {
    /// The primary name first, then its aliases.
    pub(super) names: &'static [&'static str],
    pub(super) min_args: usize,
    pub(super) args: Args,
    /// Whether the macro is handed its arguments and its block as they were
    /// written, to resolve what it keeps itself
    /// (`delayArgResolution` of `MacroRegistry.js`).
    pub(super) delayed: bool,
    pub(super) look_up: fn(&mut Lookup) -> Option<String>,
}

impl Def {
    /// What a macro that reads one value and takes no argument leaves as it is,
    /// so that a table says only where an entry differs from that.
    pub(super) const PLAIN: Self = Self {
        names: &[],
        min_args: 0,
        args: NONE,
        delayed: false,
        look_up: |_| None,
    };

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

    fn answers_to(&self, name: &str) -> bool {
        self.names
            .iter()
            .any(|known| known.eq_ignore_ascii_case(name))
    }
}

/// A macro the registry knows, and the phase its table stands in.
pub(super) struct Found {
    pub(super) def: &'static Def,
    pub(super) phase: Phase,
}

/// The macro whose name matches, ignoring case, or `None` for an unknown name.
pub(super) fn find(name: &str) -> Option<Found> {
    TABLES.iter().find_map(|&(phase, defs)| {
        defs.iter()
            .find(|def| def.answers_to(name))
            .map(|def| Found { def, phase })
    })
}

/// Every macro SillyTavern 1.19.0 registers at startup, grouped as that release
/// groups them and in the order the engine before it resolved them.
///
/// The 105 macros and 31 aliases come from the seven files of
/// `public/scripts/macros/definitions/`, from `authors-note.js` and
/// `reasoning.js`, and from the three extensions SillyTavern ships and loads
/// itself: `expressions`, `memory` and `stable-diffusion`. A macro a
/// third-party extension registers is out of scope, and so is the legacy
/// `MacrosParser` registration each of those files falls back to when the
/// current engine is off, which registers the same names a second time.
///
/// Four entries differ from those files. `charJailbreak` is an alias of
/// `charInstruction`, the name the older engine used for the same field.
/// `mesExamples` returns what `mesExamplesRaw` returns, because the formatting
/// SillyTavern adds there belongs to the prompt builder, which knows whether
/// instruct mode is on. `{{random}}` and `{{roll}}` draw on a seed the context
/// carries rather than on the browser's entropy pool, so a prompt can be run
/// twice. And `{{datetimeformat}}` reads the moment.js format tokens
/// [`clock`](super::clock) lists rather than all of them.
///
/// The instruct family spells two of its names differently in the deprecated
/// `getInstructMacros` of `public/scripts/instruct-mode.js`
/// (`instructFirstOutput`, `instructLastOutput`); these follow the registry the
/// current engine reads.
const TABLES: &[(Phase, &[Def])] = &[
    (Phase::Control, utility::CONTROL),
    (Phase::Roll, utility::ROLL),
    (Phase::Template, prompts::TEMPLATE),
    (Phase::Set, variables::SETS),
    (Phase::Add, variables::ADDS),
    (Phase::Increment, variables::INCREMENTS),
    (Phase::Decrement, variables::DECREMENTS),
    (Phase::Read, variables::READS),
    (Phase::Utility, utility::UTILITY),
    (Phase::Env, card::DEFS),
    (Phase::Env, chat::STATE),
    (Phase::Env, prompts::REGISTERED),
    (Phase::Post, utility::POST),
    (Phase::Post, chat::DEFS),
    (Phase::Post, time::DEFS),
    (Phase::Chance, utility::CHANCE),
];

/// What `{{else}}` writes where it stands, so that the `{{if}}` around it finds
/// the branch it opens. SillyTavern uses these same control characters
/// (`ELSE_MARKER` of `core-macros.js`) and takes out, once every macro has
/// answered, every one of them no `{{if}}` ate.
pub(super) const ELSE_MARKER: &str = "\u{0}\u{1f}ELSE\u{1f}\u{0}";

pub(super) const NONE: Args = Args::Fixed(&[]);
pub(super) const TEXT: Args = Args::Fixed(&[ArgType::Text]);
pub(super) const TWO_TEXTS: Args = Args::Fixed(&[ArgType::Text, ArgType::Text]);
pub(super) const INTEGER: Args = Args::Fixed(&[ArgType::Integer]);
