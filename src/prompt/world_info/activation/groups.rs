//! Narrowing one pass's candidates to the winner of each inclusion group, as
//! SillyTavern's `filterByInclusionGroups`, `filterGroupsByTimedEffects` and
//! `filterGroupsByScoring` do
//! (<https://github.com/SillyTavern/SillyTavern/blob/release/public/scripts/world-info.js>).

use super::timed::{Timed, Timer, Weighed};

/// SplitMix64's step, from Steele, Lea and Flood, "Fast splittable
/// pseudorandom number generators" (<https://doi.org/10.1145/2714064.2660195>).
const STEP: u64 = 0x9E37_79B9_7F4A_7C15;
const MIX_FIRST: u64 = 0xBF58_476D_1CE4_E5B9;
const MIX_SECOND: u64 = 0x94D0_49BB_1331_11EB;
/// How many bits an `f64` holds exactly, which is what `Math.random` fills.
const MANTISSA: u32 = 53;

/// The rolls one pass makes, where `checkWorldInfo` calls `Math.random`: a
/// probability check and an inclusion group's weighted draw.
///
/// JavaScript's generator cannot be reproduced, so the caller seeds this one
/// and a test fixes the seed.
pub(super) struct Rolls {
    state: u64,
}

impl Rolls {
    pub(super) fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// The next roll, in `[0, 1)`, as `Math.random` gives it.
    fn next(&mut self) -> f64 {
        self.state = self.state.wrapping_add(STEP);
        let mut mixed = self.state;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(MIX_FIRST);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(MIX_SECOND);
        mixed ^= mixed >> 31;
        let bits = mixed >> (u64::BITS - MANTISSA);
        bits as f64 / (1u64 << MANTISSA) as f64
    }

    /// Whether a roll of `Math.random() * 100` lands at or under `percent`,
    /// which is the probability check.
    pub(super) fn passes(&mut self, percent: i64) -> bool {
        self.next() * 100.0 <= percent as f64
    }

    /// Which of `weights` a roll of `Math.random() * total` lands in, walking
    /// them in order, or `None` when none of them holds the roll.
    fn draw(&mut self, weights: &[i64]) -> Option<usize> {
        let total: f64 = weights.iter().map(|weight| *weight as f64).sum();
        let roll = self.next() * total;
        let mut reached = 0.0;
        for (at, weight) in weights.iter().enumerate() {
            reached += *weight as f64;
            if roll <= reached {
                return Some(at);
            }
        }
        None
    }
}

/// What one pass needs to narrow its candidates to the group winners.
pub(super) struct Narrowing<'a> {
    /// Every entry the pass weighs, which `candidates` indexes into.
    pub(super) weighed: &'a [Weighed<'a>],
    /// The entries already in the prompt, by their index in `weighed`.
    pub(super) activated: &'a [usize],
    pub(super) timed: &'a Timed,
    /// `world_info_use_group_scoring`.
    pub(super) use_group_scoring: bool,
}

/// Drops from `candidates` every entry that loses its inclusion group, leaving
/// at most one winner per group.
///
/// An entry whose group has a sticky member loses to it, one that scores under
/// its group's best loses when scoring is on, one whose group already has an
/// entry in the prompt loses outright, and otherwise `group_override` or a
/// weighted roll picks the winner.
///
/// `score` gives an entry's group score by its index in
/// [`Narrowing::weighed`], and is asked only for a group that scoring is on
/// for.
pub(super) fn narrow(
    candidates: &mut Vec<usize>,
    narrowing: &Narrowing<'_>,
    rolls: &mut Rolls,
    score: impl Fn(usize) -> usize,
) {
    let mut groups = grouped(candidates, narrowing.weighed);
    if groups.is_empty() {
        return;
    }
    let sticky = by_timers(&groups, candidates, narrowing);
    by_scoring(&mut groups, candidates, narrowing, &sticky, score);
    for (at, (name, members)) in groups.iter().enumerate() {
        if sticky[at] {
            continue;
        }
        if narrowing
            .activated
            .iter()
            .any(|held| narrowing.weighed[*held].entry.group == *name)
        {
            retain(candidates, members, None);
            continue;
        }
        if members.len() <= 1 {
            continue;
        }
        let winner = prioritised(members, narrowing).or_else(|| {
            let weights: Vec<i64> = members
                .iter()
                .map(|held| narrowing.weighed[*held].entry.group_weight)
                .collect();
            rolls.draw(&weights).map(|won| members[won])
        });
        if winner.is_some() {
            retain(candidates, members, winner);
        }
    }
}

/// The groups the candidates are in, each with its members in the order the
/// candidates hold them, the groups in the order they are first named.
fn grouped<'a>(candidates: &[usize], weighed: &[Weighed<'a>]) -> Vec<(&'a str, Vec<usize>)> {
    let mut out: Vec<(&str, Vec<usize>)> = Vec::new();
    for held in candidates {
        for name in weighed[*held].entry.groups() {
            match out.iter_mut().find(|(named, _)| *named == name) {
                Some((_, members)) => members.push(*held),
                None => out.push((name, vec![*held])),
            }
        }
    }
    out
}

/// `filterGroupsByTimedEffects`: a group with a sticky member keeps only its
/// sticky members, and a member on cooldown or held by a delay loses whatever
/// else the group holds.
///
/// Returns whether each group has a sticky member, which is what makes the
/// later checks leave the group alone.
fn by_timers(
    groups: &[(&str, Vec<usize>)],
    candidates: &mut Vec<usize>,
    narrowing: &Narrowing<'_>,
) -> Vec<bool> {
    let mut sticky = Vec::new();
    for (_, members) in groups {
        let running = |timer: Timer, held: usize| {
            narrowing.timed.running(timer, narrowing.weighed[held].hash)
        };
        let has_sticky = members.iter().any(|held| running(Timer::Sticky, *held));
        if has_sticky {
            for held in members
                .iter()
                .filter(|held| !running(Timer::Sticky, **held))
            {
                drop_one(candidates, *held);
            }
        }
        sticky.push(has_sticky);
        for timer in [Timer::Cooldown, Timer::Delay] {
            for held in members.iter().filter(|held| running(timer, **held)) {
                drop_one(candidates, *held);
            }
        }
    }
    sticky
}

/// `filterGroupsByScoring`: a group that scoring is on for keeps only the
/// entries that match the most keys. An entry of its own `useGroupScoring`
/// decides for itself whether it can be dropped as a loser.
fn by_scoring(
    groups: &mut [(&str, Vec<usize>)],
    candidates: &mut Vec<usize>,
    narrowing: &Narrowing<'_>,
    sticky: &[bool],
    score: impl Fn(usize) -> usize,
) {
    for (at, (_, members)) in groups.iter_mut().enumerate() {
        let asked = |held: usize| narrowing.weighed[held].entry.use_group_scoring;
        let scoring =
            narrowing.use_group_scoring || members.iter().any(|held| asked(*held) == Some(true));
        if !scoring || sticky[at] {
            continue;
        }
        let scores: Vec<usize> = members.iter().map(|held| score(*held)).collect();
        let best = scores.iter().copied().max().unwrap_or_default();
        let mut kept = Vec::new();
        for (member, scored) in members.iter().zip(&scores) {
            let on = asked(*member).unwrap_or(narrowing.use_group_scoring);
            if on && *scored < best {
                drop_one(candidates, *member);
            } else {
                kept.push(*member);
            }
        }
        *members = kept;
    }
}

/// The member that `groupOverride` wins the group for: the one of the highest
/// order among those that ask for it.
fn prioritised(members: &[usize], narrowing: &Narrowing<'_>) -> Option<usize> {
    members
        .iter()
        .filter(|held| narrowing.weighed[**held].entry.group_override)
        .copied()
        .reduce(|best, held| {
            let order = |held: usize| narrowing.weighed[held].entry.order;
            if order(held) > order(best) {
                held
            } else {
                best
            }
        })
}

/// Drops every member of the group but `winner`.
fn retain(candidates: &mut Vec<usize>, members: &[usize], winner: Option<usize>) {
    for held in members {
        if Some(*held) != winner {
            drop_one(candidates, *held);
        }
    }
}

/// Drops one candidate, and does nothing when another group has dropped it
/// already. SillyTavern's `removeEntry` splices at `indexOf`, which for an
/// entry already gone removes the last candidate instead; an entry in two
/// groups is the only way to reach that.
fn drop_one(candidates: &mut Vec<usize>, held: usize) {
    candidates.retain(|kept| *kept != held);
}
