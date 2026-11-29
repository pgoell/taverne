//! Finding the active entries of a chat and grouping them by where they go,
//! as SillyTavern's `checkWorldInfo` and `getWorldInfoPrompt` do
//! (<https://github.com/SillyTavern/SillyTavern/blob/release/public/scripts/world-info.js>).
//!
//! One pass, so nothing an entry inserts activates another entry. Issue #42
//! adds recursion, probability, inclusion groups, the timers and vector
//! matching; until then an entry that asks for one of those is named in
//! [`Activated::unsupported`] (<https://github.com/pgoell/taverne/issues/23>).

use std::cmp::Reverse;
use std::collections::HashSet;

use super::book::{Book, Entry, Feature, Logic, Place, Role};
use super::scan::{Buffer, Haystack, Matching, matches};
use crate::prompt::macros::context::Context;
use crate::prompt::macros::context::variables::Variables;
use crate::prompt::macros::engine::evaluate;
use crate::prompt::tokens::TokenCounter;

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
    /// `world_info_budget`: the share of the context the entries may fill, in
    /// percent.
    pub budget_percent: usize,
    /// `world_info_budget_cap`: the most tokens the entries may fill whatever
    /// the share comes to, or zero for no cap.
    pub budget_cap: usize,
    /// The context the prompt is built for, in tokens.
    pub max_context: usize,
    /// The model whose tokenizer counts the budget.
    pub model: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            scan_depth: 2,
            case_sensitive: false,
            match_whole_words: false,
            include_names: true,
            budget_percent: 25,
            budget_cap: 0,
            max_context: 4096,
            model: String::new(),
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

/// An entry that asked for a feature this pass leaves out of scope.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Report {
    pub book: String,
    pub uid: i64,
    /// The entry's title, so a reader can name it without the book at hand.
    pub title: String,
    pub features: Vec<Feature>,
    /// Whether the entry is in the prompt all the same. An entry whose feature
    /// [`Feature::withholds`] is not, and neither is one the budget cut off.
    pub activated: bool,
}

/// The active entries of a chat, grouped by where they go. Each group lists
/// its entries in the order they are written into the prompt, which is the
/// reverse of the order they were weighed in, as `getWorldInfoPrompt`'s
/// `unshift` has it.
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
    /// Every entry that asked for an out-of-scope feature, in the order they
    /// were weighed in.
    pub unsupported: Vec<Report>,
    /// Whether the budget cut the pass short.
    pub over_budget: bool,
}

/// The entries of `books` that the chat activates.
///
/// A constant entry always activates. Any other activates when one of its
/// primary keys is in the newest messages and its secondary keys agree.
/// Entries are weighed chat lore first, then character lore, then global lore,
/// and within each by order, highest first, constant or not, as SillyTavern
/// does.
///
/// The budget is [`Settings::budget_percent`] of [`Settings::max_context`],
/// never under one token and never over [`Settings::budget_cap`]. An entry
/// whose content reaches the budget is left out and ends the pass, unless it
/// is one of the few that [`Entry::ignore_budget`] carries.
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
) -> Activated {
    let buffer = Buffer::new(scanned(context, settings.include_names));
    let firings = firings(books, &buffer, context, variables, settings);
    let budget = budget(settings);
    let mut text = String::new();
    let mut taken = Vec::new();
    let mut over_budget = false;
    for firing in firings.iter().filter(|firing| !firing.withheld) {
        let content = evaluate(&firing.entry.content, context, variables);
        text.push_str(&content);
        text.push('\n');
        if counter.count(&settings.model, &text) >= budget && !firing.entry.ignore_budget {
            over_budget = true;
            break;
        }
        taken.push((firing, content));
    }
    let placed: HashSet<(&str, i64)> = taken
        .iter()
        .map(|(firing, _)| (firing.book, firing.entry.uid))
        .collect();
    let mut out = Activated {
        over_budget,
        unsupported: reports(&firings, &placed),
        ..Activated::default()
    };
    for (firing, content) in taken {
        let active = Active {
            book: firing.book.to_owned(),
            uid: firing.entry.uid,
            content,
        };
        place_into(&mut out, &firing.entry.place, active);
    }
    out
}

/// An entry the chat activates, with the book it came from.
struct Firing<'a> {
    book: &'a str,
    entry: &'a Entry,
    /// Whether a feature of the entry decides activation on its own, so that
    /// the entry stays out of the prompt.
    withheld: bool,
}

fn firings<'a>(
    books: &'a [Book],
    buffer: &Buffer,
    context: &Context,
    variables: &mut Variables,
    settings: &Settings,
) -> Vec<Firing<'a>> {
    let mut weighed: Vec<(&Book, &Entry)> = books
        .iter()
        .flat_map(|book| book.entries.iter().map(move |entry| (book, entry)))
        .filter(|(_, entry)| !entry.disabled)
        .collect();
    weighed.sort_by_key(|(book, entry)| (book.group, Reverse(entry.order)));
    let mut seen = HashSet::new();
    weighed
        .into_iter()
        .filter(|(book, entry)| seen.insert((book.name.as_str(), entry.uid)))
        .filter(|(_, entry)| fires(entry, buffer, context, variables, settings))
        .map(|(book, entry)| Firing {
            book: &book.name,
            entry,
            withheld: entry.unsupported.iter().copied().any(Feature::withholds),
        })
        .collect()
}

fn fires(
    entry: &Entry,
    buffer: &Buffer,
    context: &Context,
    variables: &mut Variables,
    settings: &Settings,
) -> bool {
    if entry.constant {
        return true;
    }
    let haystack = buffer.haystack(entry.scan_depth.unwrap_or(settings.scan_depth));
    let matching = Matching {
        case_sensitive: entry.case_sensitive.unwrap_or(settings.case_sensitive),
        whole_words: entry
            .match_whole_words
            .unwrap_or(settings.match_whole_words),
    };
    entry.keys.iter().any(|key| {
        let primary = resolve(key, context, variables);
        !primary.is_empty()
            && matches(haystack, &primary, matching)
            && secondary(entry, haystack, matching, context, variables)
    })
}

/// Whether the secondary keys let a matched primary key through. A key that
/// resolves to nothing counts as missing, which is what `checkWorldInfo`'s
/// `substituted && matchKeys(...)` comes to.
fn secondary(
    entry: &Entry,
    haystack: Haystack<'_>,
    matching: Matching,
    context: &Context,
    variables: &mut Variables,
) -> bool {
    if !entry.selective || entry.secondary_keys.is_empty() {
        return true;
    }
    let (mut any, mut all) = (false, true);
    for key in &entry.secondary_keys {
        let secondary = resolve(key, context, variables);
        let hit = !secondary.is_empty() && matches(haystack, &secondary, matching);
        any |= hit;
        all &= hit;
        match entry.logic {
            Logic::AndAny if hit => return true,
            Logic::NotAll if !hit => return true,
            _ => {}
        }
    }
    matches!(
        (entry.logic, any, all),
        (Logic::NotAny, false, _) | (Logic::AndAll, _, true)
    )
}

fn reports(firings: &[Firing<'_>], placed: &HashSet<(&str, i64)>) -> Vec<Report> {
    firings
        .iter()
        .filter(|firing| !firing.entry.unsupported.is_empty())
        .map(|firing| Report {
            book: firing.book.to_owned(),
            uid: firing.entry.uid,
            title: firing.entry.title.clone(),
            features: firing.entry.unsupported.clone(),
            activated: placed.contains(&(firing.book, firing.entry.uid)),
        })
        .collect()
}

fn place_into(out: &mut Activated, place: &Place, active: Active) {
    match place {
        Place::Before => out.before.insert(0, active),
        Place::After => out.after.insert(0, active),
        Place::AnTop => out.an_top.insert(0, active),
        Place::AnBottom => out.an_bottom.insert(0, active),
        Place::EmTop => out.em_top.insert(0, active),
        Place::EmBottom => out.em_bottom.insert(0, active),
        Place::AtDepth { depth, role } => at_depth(&mut out.at_depth, *depth, *role, active),
        Place::Outlet(name) => outlet(&mut out.outlets, name, active),
    }
}

fn at_depth(groups: &mut Vec<DepthGroup>, depth: usize, role: Role, active: Active) {
    match groups
        .iter_mut()
        .find(|group| group.depth == depth && group.role == role)
    {
        Some(group) => group.entries.insert(0, active),
        None => groups.push(DepthGroup {
            depth,
            role,
            entries: vec![active],
        }),
    }
}

fn outlet(outlets: &mut Vec<Outlet>, name: &str, active: Active) {
    match outlets.iter_mut().find(|outlet| outlet.name == name) {
        Some(outlet) => outlet.entries.insert(0, active),
        None => outlets.push(Outlet {
            name: name.to_owned(),
            entries: vec![active],
        }),
    }
}

/// The messages a key is looked for in: the chat newest first, without the
/// notes SillyTavern's `coreChat` filters out, each as the speaker's name and
/// the message when names are scanned.
fn scanned(context: &Context, include_names: bool) -> impl Iterator<Item = String> {
    context
        .messages
        .iter()
        .rev()
        .filter(|message| !message.is_system)
        .map(move |message| {
            if !include_names {
                return message.text.clone();
            }
            let name = if message.is_user {
                &context.user
            } else {
                &context.char
            };
            format!("{name}: {}", message.text)
        })
}

fn resolve(text: &str, context: &Context, variables: &mut Variables) -> String {
    evaluate(text, context, variables).trim().to_owned()
}

fn budget(settings: &Settings) -> usize {
    let share = settings
        .budget_percent
        .saturating_mul(settings.max_context)
        .saturating_add(50)
        / 100;
    let budget = share.max(1);
    if settings.budget_cap > 0 {
        return budget.min(settings.budget_cap);
    }
    budget
}
