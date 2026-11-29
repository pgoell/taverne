//! What `{{random}}`, `{{roll}}` and `{{pick}}` draw on.
//!
//! `{{pick}}` has to land on the item SillyTavern lands on, so the two
//! libraries behind it are reproduced here: `getStringHash` from
//! `public/scripts/utils.js`, and the ARC4 generator of seedrandom 3.0.5 read
//! once per call. Both run on JavaScript's numbers, so a hash travels as the
//! `f64` and the decimal string JavaScript would write.

use std::cell::Cell;

/// How many dice one `{{roll}}` may throw. droll throws as many as the formula
/// asks for; stopping here keeps `{{roll::4000000000d6}}` from pinning a core.
const MAX_DICE: u32 = 1 << 16;

/// SillyTavern's `getStringHash`, over UTF-16 code units as `charCodeAt` reads
/// them. The result is a double, which is how `{{pick}}` writes it into its
/// seed string.
pub(super) fn string_hash(text: &str) -> f64 {
    let mut first: u32 = 0xdead_beef;
    let mut second: u32 = 0x41c6_ce57;
    for unit in text.encode_utf16() {
        let code = u32::from(unit);
        first = (first ^ code).wrapping_mul(2_654_435_761);
        second = (second ^ code).wrapping_mul(1_597_334_677);
    }
    let mixed = (first ^ (first >> 16)).wrapping_mul(2_246_822_507)
        ^ (second ^ (second >> 13)).wrapping_mul(3_266_489_909);
    let folded = (second ^ (second >> 16)).wrapping_mul(2_246_822_507)
        ^ (mixed ^ (mixed >> 13)).wrapping_mul(3_266_489_909);
    4_294_967_296.0 * f64::from(folded & 0x1f_ffff) + f64::from(mixed)
}

/// A double as JavaScript's `String(number)` writes it, which is the shortest
/// decimal that reads back as the same double.
fn decimal(value: f64) -> String {
    format!("{value}")
}

/// The seed `{{pick}}` hashes down to: the chat id's hash, the hash of the text
/// the engine was handed, the call's offset in that text, and the chat's reroll
/// seed, which SillyTavern leaves out while it is zero.
pub(super) fn pick_seed(chat_id: &str, content: f64, offset: usize, reroll: u64) -> String {
    let mut parts = vec![
        decimal(string_hash(chat_id)),
        decimal(content),
        offset.to_string(),
    ];
    if reroll != 0 {
        parts.push(reroll.to_string());
    }
    decimal(string_hash(&parts.join("-")))
}

/// The item `{{pick}}` lands on for a seed.
pub(super) fn pick<'a>(list: &'a [String], seed: &str) -> &'a str {
    let fraction = Arc4::new(seed).next_double();
    item(list, (fraction * list.len() as f64) as usize)
}

/// The item `{{random}}` lands on, which takes the next value off the run's
/// stream.
pub(super) fn random<'a>(list: &'a [String], stream: &Stream) -> &'a str {
    if list.is_empty() {
        return "";
    }
    item(list, (stream.next() % list.len() as u64) as usize)
}

/// One item of the list, or nothing when the list holds none, which is what
/// SillyTavern answers for a list it cannot draw from.
fn item(list: &[String], at: usize) -> &str {
    list.get(at).map_or("", String::as_str)
}

/// The list a macro that takes one picks from.
///
/// A call that arrived with a single argument is split the way
/// `readSingleArgsRandomList` splits it: on `::` when it holds any, because
/// `{{random:a::b}}` leaves the whole list in one argument, and on commas
/// otherwise, where `\,` is a comma rather than a separator.
pub(super) fn list(args: &[String]) -> Vec<String> {
    let [single] = args else {
        return args.to_vec();
    };
    let pieces = if single.contains("::") {
        single.split("::").map(str::to_owned).collect()
    } else {
        split_commas(single)
    };
    pieces
        .iter()
        .map(|piece| piece.trim().replace("\\,", ","))
        .collect()
}

fn split_commas(text: &str) -> Vec<String> {
    let mut pieces = vec![String::new()];
    let mut rest = text.chars().peekable();
    while let Some(character) = rest.next() {
        let last = pieces.last_mut().expect("there is always a last piece");
        match character {
            '\\' if rest.peek() == Some(&',') => {
                rest.next();
                last.push_str("\\,");
            }
            ',' => pieces.push(String::new()),
            _ => last.push(character),
        }
    }
    pieces
}

/// The values `{{random}}` and `{{roll}}` draw during one run.
///
/// SillyTavern asks the browser for fresh entropy on every call, which a server
/// cannot reproduce and a test cannot pin. A seed the caller fills, plus the
/// count of what this run has already drawn, keeps every draw different, every
/// prompt its own, and every test exact.
pub(super) struct Stream<'a> {
    pub(super) seed: u64,
    pub(super) drawn: &'a Cell<u64>,
}

impl Stream<'_> {
    fn next(&self) -> u64 {
        let index = self.drawn.get();
        self.drawn.set(index + 1);
        let mut state = self
            .seed
            .wrapping_add(index.wrapping_add(1).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        state = (state ^ (state >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        state = (state ^ (state >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        state ^ (state >> 31)
    }
}

/// The total of `formula`, thrown with dice drawn from `seed`, or `None` for a
/// formula `{{roll}}` would refuse.
pub(crate) fn roll(formula: &str, seed: u64) -> Option<i64> {
    let drawn = Cell::new(0);
    Dice::parse(formula).map(|dice| {
        dice.roll(&Stream {
            seed,
            drawn: &drawn,
        })
    })
}

/// A dice formula in droll 0.2.1's notation, which is what `{{roll}}` takes.
pub(super) struct Dice {
    count: u32,
    sides: u32,
    modifier: i64,
}

impl Dice {
    /// Reads `<count>d<sides><modifier>` as `droll.parse`'s
    /// `/^([1-9]\d*)?d([1-9]\d*)([+-]\d+)?$/i` reads it, and a bare number the
    /// way `{{roll}}` does, as one die of that many sides.
    pub(super) fn parse(formula: &str) -> Option<Self> {
        if let Some(sides) = digits(formula) {
            return Some(Self {
                count: 1,
                sides,
                modifier: 0,
            });
        }
        let (count, rest) = formula.split_once(['d', 'D'])?;
        let (sides, modifier) = match rest.find(['+', '-']) {
            Some(at) => (&rest[..at], Some(&rest[at..])),
            None => (rest, None),
        };
        let count = if count.is_empty() { 1 } else { digits(count)? };
        if count > MAX_DICE {
            return None;
        }
        Some(Self {
            count,
            sides: digits(sides)?,
            modifier: match modifier {
                None => 0,
                Some(text) => signed(text)?,
            },
        })
    }

    /// Throws every die and adds the modifier, as `droll.roll` does.
    pub(super) fn roll(&self, stream: &Stream) -> i64 {
        let total: i64 = (0..self.count)
            .map(|_| 1 + (stream.next() % u64::from(self.sides)) as i64)
            .sum();
        total.saturating_add(self.modifier)
    }
}

/// A count of dice or of sides: digits, no sign, no zero and no leading zero.
fn digits(text: &str) -> Option<u32> {
    let shaped = !text.is_empty()
        && !text.starts_with('0')
        && text.bytes().all(|byte| byte.is_ascii_digit());
    if !shaped {
        return None;
    }
    text.parse().ok()
}

/// A modifier: a sign and digits, where a leading zero is allowed.
fn signed(text: &str) -> Option<i64> {
    let rest = text.strip_prefix(['+', '-'])?;
    let shaped = !rest.is_empty() && rest.bytes().all(|byte| byte.is_ascii_digit());
    if !shaped {
        return None;
    }
    let size: i64 = rest.parse().ok()?;
    Some(if text.starts_with('-') { -size } else { size })
}

/// The ARC4 generator of seedrandom 3.0.5, seeded from a string as the library
/// seeds it, including the batch of 256 outputs it throws away
/// (RC4-drop[256]).
struct Arc4 {
    state: [u8; 256],
    at: u8,
    swap: u8,
}

impl Arc4 {
    fn new(seed: &str) -> Self {
        let (key, length) = mixkey(seed);
        let mut state = [0u8; 256];
        for (index, slot) in state.iter_mut().enumerate() {
            *slot = index as u8;
        }
        let mut scramble = 0u8;
        for index in 0..256 {
            let held = state[index];
            scramble = scramble
                .wrapping_add(key[index % length])
                .wrapping_add(held);
            state[index] = state[usize::from(scramble)];
            state[usize::from(scramble)] = held;
        }
        let mut arc4 = Self {
            state,
            at: 0,
            swap: 0,
        };
        for _ in 0..256 {
            arc4.step();
        }
        arc4
    }

    fn step(&mut self) -> u8 {
        self.at = self.at.wrapping_add(1);
        let held = self.state[usize::from(self.at)];
        self.swap = self.swap.wrapping_add(held);
        self.state[usize::from(self.at)] = self.state[usize::from(self.swap)];
        self.state[usize::from(self.swap)] = held;
        let at = self.state[usize::from(self.at)].wrapping_add(held);
        self.state[usize::from(at)]
    }

    /// `count` outputs read as one number, seedrandom's `g`.
    fn chunk(&mut self, count: u32) -> f64 {
        (0..count).fold(0.0, |value, _| value * 256.0 + f64::from(self.step()))
    }

    /// seedrandom's own `prng`: a double in `[0, 1)` carrying randomness in
    /// every bit of the mantissa.
    fn next_double(&mut self) -> f64 {
        const SIGNIFICANCE: f64 = 4_503_599_627_370_496.0;
        let mut numerator = self.chunk(6);
        let mut denominator = 281_474_976_710_656.0;
        let mut extra = 0u32;
        while numerator < SIGNIFICANCE {
            numerator = (numerator + f64::from(extra)) * 256.0;
            denominator *= 256.0;
            extra = u32::from(self.step());
        }
        while numerator >= SIGNIFICANCE * 2.0 {
            numerator /= 2.0;
            denominator /= 2.0;
            extra >>= 1;
        }
        (numerator + f64::from(extra)) / denominator
    }
}

/// seedrandom's `mixkey`, which folds a seed string into the ARC4 key and
/// answers how long that key is. The smear it carries only bites a seed of more
/// than 256 code units, where a slot is written twice.
fn mixkey(seed: &str) -> ([u8; 256], usize) {
    let mut key = [0u8; 256];
    let mut written = [false; 256];
    let mut length = 0usize;
    let mut smear: i32 = 0;
    for (index, unit) in seed.encode_utf16().enumerate() {
        let slot = index & 255;
        if written[slot] {
            smear ^= i32::from(key[slot]) * 19;
        }
        key[slot] = (smear.wrapping_add(i32::from(unit)) & 255) as u8;
        written[slot] = true;
        length = length.max(slot + 1);
    }
    (key, length.max(1))
}
