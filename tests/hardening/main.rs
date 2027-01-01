//! Inputs a card, a preset or a script could carry, made at random from fixed
//! seeds: whatever they hold, reading and running them ends soon, panics
//! nowhere and stays within its limits.

mod macros;
mod regex;
mod script;

use std::time::{Duration, Instant};

/// The longest one input may take. It is generous, because the tests run
/// unoptimized and beside others.
const PATIENCE: Duration = Duration::from_secs(10);

/// `xorshift64*`, so that a failing seed fails again.
struct Dice(u64);

impl Dice {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15))
    }

    /// A number below `count`.
    fn below(&mut self, count: usize) -> usize {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let drawn = self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33;
        usize::try_from(drawn).expect("31 bits") % count
    }

    fn of<'a, T: ?Sized>(&mut self, list: &[&'a T]) -> &'a T {
        list[self.below(list.len())]
    }

    /// Up to `most` of `parts`, one after the other.
    fn text(&mut self, parts: &[&str], most: usize) -> String {
        let count = self.below(most + 1);
        (0..count).map(|_| self.of(parts)).collect()
    }
}

/// Runs `work` and fails when it takes longer than [`PATIENCE`].
fn soon<T>(what: &str, work: impl FnOnce() -> T) -> T {
    let started = Instant::now();
    let made = work();
    let took = started.elapsed();
    assert!(took < PATIENCE, "{what} took {took:?}");
    made
}
