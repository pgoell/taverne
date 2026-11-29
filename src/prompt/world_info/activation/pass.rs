//! One scan of a chat for the entries it activates: SillyTavern's
//! `checkWorldInfo` loop, its scan states, its probability and budget checks,
//! and the recursion and "min activations" that decide whether another pass
//! follows
//! (<https://github.com/SillyTavern/SillyTavern/blob/release/public/scripts/world-info.js>).

use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::HashSet;
use std::mem;

use super::candidates::Gate;
use super::groups::{Narrowing, Rolls, narrow};
use super::scan::Buffer;
use super::timed::{Timed, Timer, Weighed};
use super::{Report, Scan, Settings};
use crate::prompt::macros::context::Context;
use crate::prompt::macros::context::variables::Variables;
use crate::prompt::tokens::TokenCounter;
use crate::prompt::world_info::book::{Book, CERTAIN, Entry, Place, Source};

/// Which pass the loop is on, `scan_state`. The state `NONE` that stops the
/// loop is `None` here.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum State {
    /// `INITIAL`: the first pass over the chat.
    Initial,
    /// `RECURSION`: a pass that also scans what the earlier passes activated.
    Recursion,
    /// `MIN_ACTIVATIONS`: a pass over a chat depth widened by one message.
    MinActivations,
}

/// An entry the scan put in the prompt.
pub(super) struct Taken {
    pub(super) book: String,
    pub(super) uid: i64,
    pub(super) place: Place,
    pub(super) content: String,
}

/// What one scan produced.
pub(super) struct Outcome {
    /// The entries in the prompt, highest order first, which is the order they
    /// are written from.
    pub(super) taken: Vec<Taken>,
    pub(super) reported: Vec<Report>,
    pub(super) over_budget: bool,
}

/// Runs the scan and leaves the timers it changed in `scan.header`.
pub(super) fn run(
    books: &[Book],
    context: &Context,
    variables: &mut Variables,
    settings: &Settings,
    counter: &TokenCounter,
    scan: &mut Scan<'_>,
) -> Outcome {
    let held = RefCell::new(mem::take(variables));
    let weighed = weighed(books);
    let messages = context
        .messages
        .iter()
        .filter(|message| !message.is_system)
        .count();
    let mut timed = Timed::read(scan.header, &weighed, messages);
    let mut levels: Vec<usize> = weighed
        .iter()
        .map(|weighed| weighed.entry.delay_until_recursion)
        .filter(|level| *level > 0)
        .collect();
    levels.sort_unstable();
    levels.dedup();
    let mut pass = Pass {
        buffer: Buffer::new(
            scanned(context, settings.include_names),
            sources(context, scan),
        ),
        resolved: vec![None; weighed.len()],
        level: if levels.is_empty() {
            0
        } else {
            levels.remove(0)
        },
        levels,
        weighed: &weighed,
        timed: &timed,
        context,
        variables: &held,
        settings,
        counter,
        trigger: &scan.trigger,
        character: &scan.character,
        tags: &scan.tags,
        rolls: Rolls::new(scan.seed),
        messages,
        budget: budget(settings),
        activated: Vec::new(),
        failed: Vec::new(),
        reported: Vec::new(),
        recursed: String::new(),
        over_budget: false,
    };
    pass.run();
    let Pass {
        activated,
        reported,
        over_budget,
        mut resolved,
        ..
    } = pass;
    *variables = held.into_inner();
    timed.start(activated.iter().map(|at| &weighed[*at]));
    timed.write(scan.header);
    Outcome {
        taken: taken(&activated, &weighed, &mut resolved),
        reported: reported
            .into_iter()
            .map(|at| Report {
                book: weighed[at].book.to_owned(),
                uid: weighed[at].entry.uid,
                title: weighed[at].entry.title.clone(),
                features: weighed[at].entry.unsupported.clone(),
            })
            .collect(),
        over_budget,
    }
}

/// The entries in the prompt, sorted by order highest first as
/// `getWorldInfoPrompt` sorts them again before it writes them out. Entries of
/// one order keep the order they activated in.
fn taken(
    activated: &[usize],
    weighed: &[Weighed<'_>],
    resolved: &mut [Option<String>],
) -> Vec<Taken> {
    let mut order: Vec<usize> = activated.to_vec();
    order.sort_by_key(|at| Reverse(weighed[*at].entry.order));
    order
        .into_iter()
        .map(|at| Taken {
            book: weighed[at].book.to_owned(),
            uid: weighed[at].entry.uid,
            place: weighed[at].entry.place.clone(),
            content: resolved[at].take().unwrap_or_default(),
        })
        .collect()
}

/// Every entry of every book, weighed chat lore first, then character lore,
/// then global lore, and within each by order, highest first. An entry of one
/// book and id is weighed once.
fn weighed(books: &[Book]) -> Vec<Weighed<'_>> {
    let mut sorted: Vec<(&Book, &Entry)> = books
        .iter()
        .flat_map(|book| book.entries.iter().map(move |entry| (book, entry)))
        .collect();
    sorted.sort_by_key(|(book, entry)| (book.group, Reverse(entry.order)));
    let mut seen = HashSet::new();
    sorted
        .into_iter()
        .filter(|(book, entry)| seen.insert((book.name.as_str(), entry.uid)))
        .map(|(book, entry)| Weighed::new(&book.name, entry))
        .collect()
}

/// The texts outside the chat an entry may scan, `WIGlobalScanData`.
fn sources(context: &Context, scan: &Scan<'_>) -> Vec<(Source, String)> {
    vec![
        (Source::PersonaDescription, context.persona.clone()),
        (Source::CharacterDescription, context.description.clone()),
        (Source::CharacterPersonality, context.personality.clone()),
        (Source::CharacterDepthPrompt, scan.depth_prompt.clone()),
        (Source::Scenario, context.scenario.clone()),
        (Source::CreatorNotes, scan.creator_notes.clone()),
    ]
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

/// What one scan carries from pass to pass.
struct Pass<'a> {
    weighed: &'a [Weighed<'a>],
    buffer: Buffer,
    timed: &'a Timed,
    context: &'a Context,
    variables: &'a RefCell<Variables>,
    settings: &'a Settings,
    counter: &'a TokenCounter,
    trigger: &'a str,
    character: &'a str,
    tags: &'a [String],
    rolls: Rolls,
    /// `chat.length`: how many messages the chat holds.
    messages: usize,
    budget: usize,
    /// `allActivatedEntries`, by index into `weighed`, in the order they
    /// activated.
    activated: Vec<usize>,
    /// `failedProbabilityChecks`: a roll is never taken twice.
    failed: Vec<usize>,
    /// The entries whose out-of-scope feature kept them out of the prompt.
    reported: Vec<usize>,
    /// `allActivatedText`: the content that has fed a recursion pass, whose
    /// tokens the budget counts.
    recursed: String,
    /// Each entry's content with its macros resolved, once resolved.
    resolved: Vec<Option<String>>,
    /// `token_budget_overflowed`.
    over_budget: bool,
    /// `availableRecursionDelayLevels`: the delay-until-recursion levels no
    /// pass has opened yet, lowest first.
    levels: Vec<usize>,
    /// `currentRecursionDelayLevel`.
    level: usize,
}

impl Pass<'_> {
    fn run(&mut self) {
        let mut state = Some(State::Initial);
        let mut count = 0;
        while let Some(current) = state {
            let steps = self.settings.max_recursion_steps;
            if steps > 0 && steps <= count {
                break;
            }
            count += 1;
            let mut candidates = self.candidates(current);
            self.withhold(&mut candidates);
            self.narrow(&mut candidates, current);
            self.take(&candidates);
            let feeding: Vec<usize> = candidates
                .into_iter()
                .filter(|at| {
                    !self.failed.contains(at) && !self.weighed[*at].entry.prevent_recursion
                })
                .collect();
            state = self.next(current, &feeding);
            if state.is_some() {
                self.feed(&feeding);
            }
        }
    }

    /// The entries this pass may activate, sticky ones first and the rest in
    /// the order they were weighed, which is the order the budget spends on
    /// them.
    fn candidates(&self, state: State) -> Vec<usize> {
        let gate = self.gate();
        let mut now: Vec<usize> = (0..self.weighed.len())
            .filter(|at| !self.spent(*at))
            .filter(|at| gate.fires(*at, state))
            .collect();
        now.sort_by_key(|at| (!self.running(*at, Timer::Sticky), *at));
        now
    }

    /// Whether an earlier pass has already settled the entry.
    fn spent(&self, at: usize) -> bool {
        self.failed.contains(&at) || self.activated.contains(&at) || self.reported.contains(&at)
    }

    /// Takes the entries that ask for an out-of-scope feature out of the
    /// candidates and reports them instead.
    fn withhold(&mut self, candidates: &mut Vec<usize>) {
        let withheld: Vec<usize> = candidates
            .iter()
            .copied()
            .filter(|at| !self.weighed[*at].entry.unsupported.is_empty())
            .collect();
        candidates.retain(|at| !withheld.contains(at));
        self.reported.extend(withheld);
    }

    /// Narrows the candidates to the winner of each inclusion group. The
    /// scores are worked out up front, because the roll and the groups cannot
    /// borrow the pass at once.
    fn narrow(&mut self, candidates: &mut Vec<usize>, state: State) {
        let wanted = self.settings.use_group_scoring
            || candidates
                .iter()
                .any(|at| self.weighed[*at].entry.use_group_scoring == Some(true));
        let gate = self.gate();
        let scores: Vec<(usize, usize)> = if wanted {
            candidates
                .iter()
                .map(|at| (*at, gate.score(*at, state)))
                .collect()
        } else {
            Vec::new()
        };
        let narrowing = Narrowing {
            weighed: self.weighed,
            activated: &self.activated,
            timed: self.timed,
            use_group_scoring: self.settings.use_group_scoring,
        };
        narrow(candidates, &narrowing, &mut self.rolls, |at| {
            scores
                .iter()
                .find(|(held, _)| *held == at)
                .map_or(0, |(_, score)| *score)
        });
    }

    /// Rolls for each candidate in turn and puts the ones that pass in the
    /// prompt until the budget is spent. Once it is, only an entry that
    /// ignores the budget still goes in, and the pass stops as soon as none is
    /// left.
    fn take(&mut self, candidates: &[usize]) {
        let spent = self.counter.count(&self.settings.model, &self.recursed);
        let mut content = String::new();
        let mut ignoring = candidates
            .iter()
            .filter(|at| self.weighed[**at].entry.ignore_budget)
            .count();
        for at in candidates {
            let ignores = self.weighed[*at].entry.ignore_budget;
            ignoring -= usize::from(ignores);
            if self.over_budget && !ignores {
                if ignoring > 0 {
                    continue;
                }
                break;
            }
            if !self.rolled(*at) {
                self.failed.push(*at);
                continue;
            }
            content.push_str(&self.resolve_content(*at));
            content.push('\n');
            if !ignores && spent + self.counter.count(&self.settings.model, &content) >= self.budget
            {
                self.over_budget = true;
                continue;
            }
            self.activated.push(*at);
        }
    }

    /// `verifyProbability`: an entry that uses probability has to roll at or
    /// under it. A sticky entry does not roll again.
    fn rolled(&mut self, at: usize) -> bool {
        let entry = self.weighed[at].entry;
        let (uses, probability) = (entry.use_probability, entry.probability);
        if !uses || probability >= CERTAIN || self.running(at, Timer::Sticky) {
            return true;
        }
        self.rolls.passes(probability)
    }

    /// Which pass follows this one, and widens the scan depth when "min
    /// activations" asks for another look at the chat.
    fn next(&mut self, current: State, feeding: &[usize]) -> Option<State> {
        if self.settings.recursive && !self.over_budget {
            if !feeding.is_empty() {
                return Some(State::Recursion);
            }
            if current == State::MinActivations && self.buffer.has_recursed() {
                return Some(State::Recursion);
            }
        }
        if !self.over_budget && self.wants_more() {
            self.buffer.advance();
            return Some(State::MinActivations);
        }
        if self.levels.is_empty() {
            return None;
        }
        self.level = self.levels.remove(0);
        Some(State::Recursion)
    }

    /// Whether "min activations" has entries left to find and depth left to
    /// widen into.
    fn wants_more(&self) -> bool {
        let min = self.settings.min_activations;
        if min == 0 || self.activated.len() >= min {
            return false;
        }
        let depth = self.buffer.depth(self.settings.scan_depth);
        let cap = self.settings.min_activations_depth_max;
        !((cap > 0 && depth > cap) || depth > self.messages)
    }

    /// `addRecurse`: puts what this pass activated where the next pass scans
    /// it, and counts its tokens against the budget.
    fn feed(&mut self, feeding: &[usize]) {
        let text: Vec<String> = feeding.iter().map(|at| self.resolve_content(*at)).collect();
        let text = text.join("\n");
        if text.is_empty() {
            return;
        }
        self.recursed = format!("{text}\n{}", self.recursed);
        self.buffer.recurse(text);
    }

    /// What this pass may activate one entry on, which nothing in the pass
    /// changes while the loop body runs.
    fn gate(&self) -> Gate<'_> {
        Gate {
            weighed: self.weighed,
            buffer: &self.buffer,
            timed: self.timed,
            context: self.context,
            variables: self.variables,
            settings: self.settings,
            trigger: self.trigger,
            character: self.character,
            tags: self.tags,
            level: self.level,
        }
    }

    fn running(&self, at: usize, timer: Timer) -> bool {
        self.timed.running(timer, self.weighed[at].hash)
    }

    fn resolve_content(&mut self, at: usize) -> String {
        if self.resolved[at].is_none() {
            self.resolved[at] = Some(self.gate().content(at));
        }
        self.resolved[at].clone().unwrap_or_default()
    }
}
