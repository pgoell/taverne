//! Finding the active entries of a chat and grouping them by where they go,
//! as SillyTavern's `checkWorldInfo` and `getWorldInfoPrompt` do
//! (<https://github.com/SillyTavern/SillyTavern/blob/release/public/scripts/world-info.js>).

mod candidates;
mod groups;
mod pass;
mod scan;
mod timed;

/// Reading and writing one entry's timer in a chat header, which the
/// `/wi-get-timed-effect` and `/wi-set-timed-effect` commands do without an
/// activation pass around them.
pub(crate) use timed::{kept as kept_timer, set_kept as set_kept_timer};

use serde_json::Value;

use super::book::{Book, Place, Role};
use crate::prompt::macros::context::variables::Variables;
use crate::prompt::macros::context::{Clock, Context};
use crate::prompt::tokens::TokenCounter;

/// How character and global books are ordered relative to each other,
/// `world_info_character_strategy`. Chat lore always ranks first and persona
/// lore second under every strategy, as SillyTavern's `getSortedEntries` does.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Strategy {
    /// `0`: weigh character and global entries together by `order` alone.
    Evenly,
    /// `1`: character lore before global lore.
    #[default]
    CharacterFirst,
    /// `2`: global lore before character lore.
    GlobalFirst,
}

impl Strategy {
    /// Maps SillyTavern's `world_info_character_strategy` integer.
    #[must_use]
    pub fn of(number: u64) -> Self {
        match number {
            0 => Self::Evenly,
            2 => Self::GlobalFirst,
            _ => Self::CharacterFirst,
        }
    }

    /// SillyTavern's `world_info_character_strategy` integer.
    #[must_use]
    pub const fn number(self) -> u64 {
        match self {
            Self::Evenly => 0,
            Self::CharacterFirst => 1,
            Self::GlobalFirst => 2,
        }
    }
}

/// The world info settings, with the defaults SillyTavern ships.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Settings {
    /// `world_info_depth`: how many of the newest messages an entry scans
    /// unless it names its own depth. At zero only constant entries activate.
    pub scan_depth: usize,
    /// `world_info_case_sensitive`.
    pub case_sensitive: bool,
    /// `world_info_match_whole_words`.
    pub match_whole_words: bool,
    /// `world_info_include_names`: whether the speaker's name is scanned along
    /// with the message.
    pub include_names: bool,
    /// `world_info_recursive`: whether the content of an activated entry is
    /// scanned for keys of its own.
    pub recursive: bool,
    /// `world_info_max_recursion_steps`: how many passes the scan may make at
    /// most, or zero for no limit.
    pub max_recursion_steps: usize,
    /// `world_info_min_activations`: how many entries the scan keeps widening
    /// its depth for, or zero to scan the named depth only.
    pub min_activations: usize,
    /// `world_info_min_activations_depth_max`: how deep "min activations" may
    /// widen the scan, or zero to stop at the chat's length.
    pub min_activations_depth_max: usize,
    /// `world_info_use_group_scoring`: whether an inclusion group is won by
    /// the entry that matches the most keys rather than by a roll.
    pub use_group_scoring: bool,
    /// `world_info_budget`: the share of the context the entries may fill, in
    /// percent.
    pub budget_percent: usize,
    /// `world_info_budget_cap`: the most tokens the entries may fill whatever
    /// the share comes to, or zero for no cap.
    pub budget_cap: usize,
    /// `world_info_character_strategy`: how chat, character and global books
    /// are weighed against one another.
    pub strategy: Strategy,
    /// The context the prompt is built for, in tokens.
    pub max_context: usize,
    /// The model whose tokenizer counts the budget.
    pub model: String,
    /// Weigh static entries ahead of dynamic ones so dynamic activations cannot
    /// evict static entries from the cached prefix under a tight token budget.
    pub prioritize_static: bool,
    /// Pinned clock and random seed for evaluating macros inside static entries
    /// while a provider cache entry stays warm.
    pub prefix_seed: Option<(Clock, u64)>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            scan_depth: 2,
            case_sensitive: false,
            match_whole_words: false,
            include_names: true,
            recursive: false,
            max_recursion_steps: 0,
            min_activations: 0,
            min_activations_depth_max: 0,
            use_group_scoring: false,
            budget_percent: 25,
            budget_cap: 0,
            strategy: Strategy::CharacterFirst,
            max_context: 4096,
            model: String::new(),
            prioritize_static: false,
            prefix_seed: None,
        }
    }
}

/// What one scan weighs besides the books, the chat and the settings:
/// `WIGlobalScanData`, the character a `characterFilter` names, the chat
/// header the timers live in, and the seed the rolls start from.
#[derive(Debug, Eq, PartialEq)]
pub struct Scan<'a> {
    /// `globalScanData.trigger`: which generation started the scan, which an
    /// entry's `triggers` may narrow it to.
    pub trigger: String,
    /// `getCharaFilename()`: the card's file name, which a `characterFilter`
    /// names.
    pub character: String,
    /// The ids of the tags the character carries, which a `characterFilter`
    /// names.
    pub tags: Vec<String>,
    /// `globalScanData.creatorNotes`.
    pub creator_notes: String,
    /// `globalScanData.characterDepthPrompt`.
    pub depth_prompt: String,
    /// The chat header, whose `chat_metadata.timedWorldInfo` holds the sticky
    /// and cooldown timers. The scan drops the timers the chat has outrun and
    /// writes back the ones this turn starts, so the caller only has to save
    /// the header.
    pub header: &'a mut Value,
    /// What the probability checks and the inclusion group draws roll from.
    /// JavaScript's `Math.random` cannot be reproduced, so the caller decides
    /// the stream and a test fixes it.
    pub seed: u64,
    /// The entries a vector search activated, by book name and id, which the
    /// scan takes as if their keys had matched: SillyTavern's
    /// `WORLDINFO_FORCE_ACTIVATE`. Each still answers to its filters, timers,
    /// roll, group and the budget.
    pub forced: Vec<(String, i64)>,
}

/// `defaultGlobalScanData.trigger`: a plain reply, the generation type a scan
/// takes when the caller names none.
const NORMAL: &str = "normal";

impl<'a> Scan<'a> {
    /// A scan of a plain reply, with no character filter to answer to and no
    /// text outside the chat to scan.
    pub fn new(header: &'a mut Value) -> Self {
        Self {
            trigger: NORMAL.to_owned(),
            character: String::new(),
            tags: Vec::new(),
            creator_notes: String::new(),
            depth_prompt: String::new(),
            header,
            seed: 0,
            forced: Vec::new(),
        }
    }
}

/// An entry that is in the prompt.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Active {
    /// The name of the book the entry came from.
    pub book: String,
    pub uid: i64,
    /// The entry's content with its macros resolved, as the budget counted it.
    pub content: String,
}

/// The entries that go at one depth of the chat, as one role.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DepthGroup {
    pub depth: usize,
    pub role: Role,
    pub entries: Vec<Active>,
}

/// The entries that go in one named outlet.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Outlet {
    pub name: String,
    pub entries: Vec<Active>,
}

/// The active entries of a chat, grouped by where they go. Each group lists
/// its entries in the order they are written into the prompt, which is the
/// reverse of the order they were weighed in, as `getWorldInfoPrompt`'s
/// `unshift` has it. An outlet is the exception: SillyTavern appends to one,
/// so its entries stand highest order first.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Activated {
    /// Above the character definition.
    pub before: Vec<Active>,
    /// Below the character definition.
    pub after: Vec<Active>,
    /// Above the author's note.
    pub an_top: Vec<Active>,
    /// Below the author's note.
    pub an_bottom: Vec<Active>,
    /// Above the dialogue examples.
    pub em_top: Vec<Active>,
    /// Below the dialogue examples.
    pub em_bottom: Vec<Active>,
    /// In the chat, one group per depth and role, in the order the depths were
    /// first reached.
    pub at_depth: Vec<DepthGroup>,
    /// In a named outlet, one group per name.
    pub outlets: Vec<Outlet>,
    /// Whether the budget cut the pass short.
    pub over_budget: bool,
}

/// The entries of `books` that the chat activates.
///
/// A constant entry always activates, and so does one an earlier turn made
/// sticky. Any other activates when one of its primary keys is in the text it
/// scans and its secondary keys agree. Entries are weighed chat lore first,
/// then character lore, then global lore, and within each by order, highest
/// first, constant or not, as SillyTavern does.
///
/// The scan runs in passes. When [`Settings::recursive`] is set, the content
/// of the entries one pass activated is scanned by the next, which is what an
/// entry's `preventRecursion`, `excludeRecursion` and `delayUntilRecursion`
/// hold back. [`Settings::min_activations`] widens the scan depth a message at
/// a time until that many entries are in, and [`Settings::max_recursion_steps`]
/// caps the passes.
///
/// A candidate still has to pass its probability roll and win its inclusion
/// group, and to not be held back by a cooldown or a delay. The rolls come
/// from [`Scan::seed`], and the timers from, and back into,
/// [`Scan::header`].
///
/// The budget is [`Settings::budget_percent`] of [`Settings::max_context`],
/// never under one token and never over [`Settings::budget_cap`]. An entry
/// whose content reaches the budget is left out, and so is every entry after
/// it that does not carry [`crate::prompt::world_info::book::Entry::ignore_budget`].
///
/// Keys and content are read with their macros resolved, so `{{user}}` in a
/// key looks for the persona's name and a `{{setvar}}` in an entry writes into
/// `variables`.
pub fn activate(
    books: &[Book],
    context: &Context,
    variables: &mut Variables,
    settings: &Settings,
    counter: &TokenCounter,
    scan: &mut Scan<'_>,
) -> Activated {
    let outcome = pass::run(books, context, variables, settings, counter, scan);
    let mut out = Activated {
        over_budget: outcome.over_budget,
        ..Activated::default()
    };
    for taken in outcome.taken {
        let active = Active {
            book: taken.book,
            uid: taken.uid,
            content: taken.content,
        };
        place_into(&mut out, &taken.place, active);
    }
    for entries in [
        &mut out.before,
        &mut out.after,
        &mut out.an_top,
        &mut out.an_bottom,
        &mut out.em_top,
        &mut out.em_bottom,
    ] {
        entries.reverse();
    }
    for group in &mut out.at_depth {
        group.entries.reverse();
    }
    out
}

fn place_into(out: &mut Activated, place: &Place, active: Active) {
    match place {
        Place::Before => out.before.push(active),
        Place::After => out.after.push(active),
        Place::AnTop => out.an_top.push(active),
        Place::AnBottom => out.an_bottom.push(active),
        Place::EmTop => out.em_top.push(active),
        Place::EmBottom => out.em_bottom.push(active),
        Place::AtDepth { depth, role } => at_depth(&mut out.at_depth, *depth, *role, active),
        Place::Outlet(name) if name.is_empty() => {}
        Place::Outlet(name) => outlet(&mut out.outlets, name, active),
    }
}

fn at_depth(groups: &mut Vec<DepthGroup>, depth: usize, role: Role, active: Active) {
    match groups
        .iter_mut()
        .find(|group| group.depth == depth && group.role == role)
    {
        Some(group) => group.entries.push(active),
        None => groups.push(DepthGroup {
            depth,
            role,
            entries: vec![active],
        }),
    }
}

fn outlet(outlets: &mut Vec<Outlet>, name: &str, active: Active) {
    match outlets.iter_mut().find(|outlet| outlet.name == name) {
        Some(outlet) => outlet.entries.push(active),
        None => outlets.push(Outlet {
            name: name.to_owned(),
            entries: vec![active],
        }),
    }
}
