//! Whether one pass may activate one entry: the generation and character
//! filters `checkWorldInfo` applies before it reads an entry's keys, the
//! timers and recursion flags that hold the entry back, the key matching
//! itself, and the score an inclusion group ranks the entry by
//! (<https://github.com/SillyTavern/SillyTavern/blob/release/public/scripts/world-info.js>).

use std::cell::RefCell;
use std::rc::Rc;

use super::pass::State;
use super::scan::{Buffer, Haystack, Matching};
use super::timed::{Timed, Timer, Weighed};
use crate::prompt::macros::context::Context;
use crate::prompt::macros::context::variables::Variables;
use crate::prompt::macros::engine::evaluate;
use crate::prompt::world_info::book::{Entry, Logic, Source};

/// Everything the question needs, and nothing a pass changes while it runs, so
/// that the loop can hold its own state mutably alongside.
pub(super) struct Gate<'a> {
    pub(super) weighed: &'a [Weighed<'a>],
    pub(super) buffer: &'a Buffer,
    pub(super) timed: &'a Timed,
    pub(super) context: &'a Context,
    pub(super) variables: &'a RefCell<Variables>,
    pub(super) settings: &'a super::Settings,
    /// `globalScanData.trigger`.
    pub(super) trigger: &'a str,
    /// The card file name a `characterFilter` answers to.
    pub(super) character: &'a str,
    /// The tag ids a `characterFilter` answers to.
    pub(super) tags: &'a [String],
    /// The entries a vector search activated, by book name and id.
    pub(super) forced: &'a [(String, i64)],
    /// `currentRecursionDelayLevel`: the highest delay level a recursion pass
    /// has opened.
    pub(super) level: usize,
    pub(super) haystacks: RefCell<Vec<Reach<'a>>>,
}

pub(super) struct Reach<'a> {
    depth: Option<usize>,
    sources: &'a [Source],
    min_activations: bool,
    haystack: Rc<Haystack<'a>>,
}

impl<'a> Gate<'a> {
    /// Whether this pass activates the entry: whether its filters, timers and
    /// recursion flags leave it in play, and whether the text it scans matches
    /// its keys.
    ///
    /// A constant entry, one a vector search activated and one an earlier
    /// turn made sticky match whatever the chat says.
    pub(super) fn fires(&self, at: usize, state: State) -> bool {
        if !self.allowed(at, state) {
            return false;
        }
        let entry = self.weighed[at].entry;
        if entry.constant || self.forced(at) || self.running(at, Timer::Sticky) {
            return true;
        }
        if entry.keys.is_empty() {
            return false;
        }
        let haystack = self.haystack(at, state);
        let matching = self.matching(entry);
        let matched = self
            .keys(&entry.keys)
            .iter()
            .any(|key| haystack.matches(key, matching));
        matched && self.secondary(entry, &haystack, matching)
    }

    /// `getScore`: how many of the entry's keys the text it scans holds. A
    /// secondary key's match counts only under the logics that take one as a
    /// reason to activate, and an entry with no primary key scores nothing.
    pub(super) fn score(&self, at: usize, state: State) -> usize {
        let entry = self.weighed[at].entry;
        if entry.keys.is_empty() {
            return 0;
        }
        let haystack = self.haystack(at, state);
        let matching = self.matching(entry);
        let primary = haystack.score(&self.keys(&entry.keys), matching);
        if entry.secondary_keys.is_empty() {
            return primary;
        }
        let secondary = haystack.score(&self.keys(&entry.secondary_keys), matching);
        match entry.logic {
            Logic::AndAny => primary + secondary,
            Logic::AndAll if secondary == entry.secondary_keys.len() => primary + secondary,
            _ => primary,
        }
    }

    /// `isExternallyActivated`.
    fn forced(&self, at: usize) -> bool {
        let weighed = &self.weighed[at];
        self.forced
            .iter()
            .any(|(book, uid)| book == weighed.book && *uid == weighed.entry.uid)
    }

    /// Whether `timer` is running for the entry, `isEffectActive`.
    pub(super) fn running(&self, at: usize, timer: Timer) -> bool {
        self.timed.running(timer, &self.weighed[at])
    }

    /// The entry's content with its macros resolved, as it goes into the
    /// prompt and into the recursion buffer.
    pub(super) fn content(&self, at: usize) -> String {
        let entry = self.weighed[at].entry;
        if entry.is_static()
            && let Some((clock, random_seed)) = self.settings.prefix_seed
        {
            let pinned = Context {
                clock,
                random_seed,
                ..self.context.clone()
            };
            return evaluate(&entry.content, &pinned, &mut self.variables.borrow_mut());
        }
        evaluate(
            &entry.content,
            self.context,
            &mut self.variables.borrow_mut(),
        )
    }

    /// The checks before the keys. A sticky entry answers to none of the
    /// recursion flags, because the turn that made it sticky already let it
    /// through.
    fn allowed(&self, at: usize, state: State) -> bool {
        let entry = self.weighed[at].entry;
        if entry.disabled || !self.triggered(entry) || !self.wanted(entry) {
            return false;
        }
        if self.running(at, Timer::Delay) {
            return false;
        }
        let sticky = self.running(at, Timer::Sticky);
        if !sticky && self.running(at, Timer::Cooldown) {
            return false;
        }
        sticky || self.recursion_allows(entry, state)
    }

    /// Whether the entry's recursion flags let this pass activate it: one
    /// delayed until recursion waits for a recursion pass that has opened its
    /// level, and one excluded from recursion is left to the other passes.
    fn recursion_allows(&self, entry: &Entry, state: State) -> bool {
        if state != State::Recursion {
            return entry.delay_until_recursion == 0;
        }
        if entry.delay_until_recursion > self.level {
            return false;
        }
        !(self.settings.recursive && entry.exclude_recursion)
    }

    /// Whether the generation type that started the scan is one the entry
    /// fires for. An entry that names none fires for every type.
    fn triggered(&self, entry: &Entry) -> bool {
        entry.triggers.is_empty() || entry.triggers.iter().any(|named| named == self.trigger)
    }

    /// Whether the entry's `characterFilter` lets the chat's character
    /// through. The names and the tags are weighed on their own, so a filter
    /// that carries both keeps the entry only if neither shuts it out.
    fn wanted(&self, entry: &Entry) -> bool {
        let Some(filter) = &entry.character_filter else {
            return true;
        };
        if !filter.names.is_empty() {
            let named = filter.names.iter().any(|name| name == self.character);
            if filter.is_exclude == named {
                return false;
            }
        }
        if !filter.tags.is_empty() {
            let tagged = self.tags.iter().any(|tag| filter.tags.contains(tag));
            if filter.is_exclude == tagged {
                return false;
            }
        }
        true
    }

    /// Whether the secondary keys let a matched primary key through.
    fn secondary(&self, entry: &Entry, haystack: &Haystack, matching: Matching) -> bool {
        if !entry.selective || entry.secondary_keys.is_empty() {
            return true;
        }
        let (mut any, mut all) = (false, true);
        for key in self.keys(&entry.secondary_keys) {
            let hit = haystack.matches(&key, matching);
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

    fn haystack(&self, at: usize, state: State) -> Rc<Haystack<'a>> {
        let entry = self.weighed[at].entry;
        let min_activations = state == State::MinActivations;
        let mut haystacks = self.haystacks.borrow_mut();
        let found = haystacks.iter().find(|reach| {
            reach.depth == entry.scan_depth
                && reach.sources == entry.sources
                && reach.min_activations == min_activations
        });
        if let Some(reach) = found {
            return Rc::clone(&reach.haystack);
        }
        let haystack = Rc::new(self.buffer.haystack(
            entry,
            self.settings.scan_depth,
            min_activations,
        ));
        haystacks.push(Reach {
            depth: entry.scan_depth,
            sources: &entry.sources,
            min_activations,
            haystack: Rc::clone(&haystack),
        });
        haystack
    }

    fn matching(&self, entry: &Entry) -> Matching {
        Matching {
            case_sensitive: entry.case_sensitive.unwrap_or(self.settings.case_sensitive),
            whole_words: entry
                .match_whole_words
                .unwrap_or(self.settings.match_whole_words),
        }
    }

    /// The keys with their macros resolved and trimmed. One that resolves to
    /// nothing is kept, so that a secondary key counts as missing rather than
    /// as absent from the entry.
    fn keys(&self, keys: &[String]) -> Vec<String> {
        keys.iter()
            .map(|key| {
                evaluate(key, self.context, &mut self.variables.borrow_mut())
                    .trim()
                    .to_owned()
            })
            .collect()
    }
}
