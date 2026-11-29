use std::collections::HashMap;

use super::super::parse::Call;
use super::super::registry;

/// What pairing decided about one call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Role {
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

/// Pairs each opening tag with its closing tag, outermost first, the way
/// SillyTavern's walker does (`MacroCstWalker.js`, `#processScopedMacros`).
///
/// An opener's closing tag is the first tag of the same name after it at which
/// the closing tags outnumber the openers in between that could still take a
/// block, leaving out closing tags an earlier pair already took. SillyTavern
/// finds it by scanning forward from every opener, which costs the square of
/// the number of calls; a tree of running depths per name finds the same tag
/// in logarithmic time.
pub(super) fn roles(calls: &[(usize, &Call)]) -> Vec<Role> {
    let mut lanes = Lanes::new(calls);
    let mut roles = vec![Role::Plain; calls.len()];
    let mut open = 0;
    while open < calls.len() {
        let Some(close) = lanes.close_for(open) else {
            open += 1;
            continue;
        };
        if lanes.takes_block[open] {
            roles[open] = Role::Opens(close);
            for role in &mut roles[open + 1..=close] {
                *role = Role::Nested;
            }
            open = close + 1;
        } else {
            roles[open] = Role::Stays;
            roles[close] = Role::Stays;
            lanes.take(close);
            open += 1;
        }
    }
    for (slot, (_, call)) in calls.iter().enumerate() {
        if call.closing && roles[slot] == Role::Plain {
            roles[slot] = Role::Stays;
        }
    }
    roles
}

/// The calls grouped by name, ignoring case, each group with a [`Depths`] over
/// its calls: an opener that could take a block counts one up, a closing tag
/// one down, and anything else nothing.
struct Lanes {
    takes_block: Vec<bool>,
    closing: Vec<bool>,
    /// For each call, its group and its place in that group.
    place: Vec<(usize, usize)>,
    slots: Vec<Vec<usize>>,
    depths: Vec<Depths>,
}

impl Lanes {
    fn new(calls: &[(usize, &Call)]) -> Self {
        let takes_block: Vec<bool> = calls
            .iter()
            .map(|(_, call)| !call.closing && opens_block(call))
            .collect();
        let closing: Vec<bool> = calls.iter().map(|(_, call)| call.closing).collect();
        let mut groups: HashMap<String, usize> = HashMap::new();
        let mut slots: Vec<Vec<usize>> = Vec::new();
        let mut place = Vec::with_capacity(calls.len());
        for (slot, (_, call)) in calls.iter().enumerate() {
            let group = *groups
                .entry(call.name.to_ascii_lowercase())
                .or_insert_with(|| {
                    slots.push(Vec::new());
                    slots.len() - 1
                });
            place.push((group, slots[group].len()));
            slots[group].push(slot);
        }
        let depths = slots
            .iter()
            .map(|group| {
                let steps: Vec<i64> = group
                    .iter()
                    .map(|&slot| step(takes_block[slot], closing[slot]))
                    .collect();
                Depths::new(&steps)
            })
            .collect();
        Self {
            takes_block,
            closing,
            place,
            slots,
            depths,
        }
    }

    fn close_for(&self, open: usize) -> Option<usize> {
        if self.closing[open] {
            return None;
        }
        let (group, at) = self.place[open];
        let found = self.depths[group].first_drop(at + 1)?;
        Some(self.slots[group][found])
    }

    /// Leaves a closing tag out of every later search.
    fn take(&mut self, close: usize) {
        let (group, at) = self.place[close];
        self.depths[group].set(at, 0);
    }
}

fn step(takes_block: bool, closing: bool) -> i64 {
    match (takes_block, closing) {
        (_, true) => -1,
        (true, false) => 1,
        (false, false) => 0,
    }
}

fn opens_block(call: &Call) -> bool {
    registry::find(&call.name).is_some_and(|found| found.def.accepts_block(call.args.len()))
}

/// A segment tree over steps of -1, 0 and 1 that finds the first place from a
/// start at which the running sum reaches -1.
struct Depths {
    len: usize,
    sum: Vec<i64>,
    /// The lowest running sum over any non-empty start of the segment.
    low: Vec<i64>,
}

impl Depths {
    fn new(steps: &[i64]) -> Self {
        let len = steps.len();
        let mut tree = Self {
            len,
            sum: vec![0; 4 * len.max(1)],
            low: vec![0; 4 * len.max(1)],
        };
        if len > 0 {
            tree.build(1, 0, len, steps);
        }
        tree
    }

    fn build(&mut self, node: usize, lo: usize, hi: usize, steps: &[i64]) {
        if hi - lo == 1 {
            self.sum[node] = steps[lo];
            self.low[node] = steps[lo];
            return;
        }
        let mid = lo.midpoint(hi);
        self.build(2 * node, lo, mid, steps);
        self.build(2 * node + 1, mid, hi, steps);
        self.pull(node);
    }

    fn pull(&mut self, node: usize) {
        let (left, right) = (2 * node, 2 * node + 1);
        self.sum[node] = self.sum[left] + self.sum[right];
        self.low[node] = self.low[left].min(self.sum[left] + self.low[right]);
    }

    fn set(&mut self, at: usize, value: i64) {
        self.set_in(1, 0, self.len, at, value);
    }

    fn set_in(&mut self, node: usize, lo: usize, hi: usize, at: usize, value: i64) {
        if hi - lo == 1 {
            self.sum[node] = value;
            self.low[node] = value;
            return;
        }
        let mid = lo.midpoint(hi);
        if at < mid {
            self.set_in(2 * node, lo, mid, at, value);
        } else {
            self.set_in(2 * node + 1, mid, hi, at, value);
        }
        self.pull(node);
    }

    fn first_drop(&self, from: usize) -> Option<usize> {
        if from >= self.len {
            return None;
        }
        let mut running = 0;
        self.find(1, 0, self.len, from, &mut running)
    }

    fn find(
        &self,
        node: usize,
        lo: usize,
        hi: usize,
        from: usize,
        running: &mut i64,
    ) -> Option<usize> {
        if hi <= from {
            return None;
        }
        if lo >= from && *running + self.low[node] > -1 {
            *running += self.sum[node];
            return None;
        }
        if hi - lo == 1 {
            return Some(lo);
        }
        let mid = lo.midpoint(hi);
        if let Some(found) = self.find(2 * node, lo, mid, from, running) {
            return Some(found);
        }
        self.find(2 * node + 1, mid, hi, from, running)
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::parse::{self, Node};
    use super::*;

    /// SillyTavern's own search: from each opener, scan forward over the tags
    /// of its name that are still free.
    fn scanned(calls: &[(usize, &Call)]) -> Vec<Role> {
        let mut roles = vec![Role::Plain; calls.len()];
        for open in 0..calls.len() {
            if calls[open].1.closing || roles[open] != Role::Plain {
                continue;
            }
            let Some(close) = scanned_close(calls, &roles, open) else {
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

    fn scanned_close(calls: &[(usize, &Call)], roles: &[Role], open: usize) -> Option<usize> {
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

    #[test]
    fn the_tree_pairs_every_text_as_the_forward_scan_does() {
        let parts = [
            "{{if::1}}",
            "{{if}}",
            "{{/if}}",
            "{{IF::0}}",
            "{{/If}}",
            "{{getvar::a}}",
            "{{getvar}}",
            "{{/getvar}}",
            "{{setvar::a}}",
            "{{setvar::a::b}}",
            "{{/setvar}}",
            "{{user}}",
            "{{/user}}",
            "{{trim}}",
            "{{/trim}}",
            "{{reverse}}",
            "{{/reverse}}",
            "x",
            "{{foo}}",
            "{{/foo}}",
            "{{else}}",
        ];
        let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            usize::try_from(seed % 1_000_003).unwrap_or_default()
        };
        for _ in 0..20_000 {
            let text: String = (0..next() % 14)
                .map(|_| parts[next() % parts.len()])
                .collect();
            let nodes = parse::parse(&text);
            let calls: Vec<(usize, &Call)> = nodes
                .iter()
                .enumerate()
                .filter_map(|(at, node)| match node {
                    Node::Call(call) => Some((at, call)),
                    Node::Text(_) => None,
                })
                .collect();
            assert_eq!(roles(&calls), scanned(&calls), "for {text:?}");
        }
    }
}
