//! The sticky, cooldown and delay timers a chat keeps for its world info
//! entries, as SillyTavern's `WorldInfoTimedEffects` keeps them in
//! `chat_metadata.timedWorldInfo`
//! (<https://github.com/SillyTavern/SillyTavern/blob/release/public/scripts/world-info.js>).

use std::cell::OnceCell;

use serde_json::{Map, Value, json};

use crate::prompt::world_info::book::Entry;

/// The chat header field the timers live under.
const METADATA: &str = "chat_metadata";
/// The `chat_metadata` field the timers live under.
const TIMED: &str = "timedWorldInfo";

/// Which timer holds an entry back or keeps it in, `TimedEffectType`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Timer {
    /// The entry stays active for as many more messages.
    Sticky,
    /// The entry cannot activate again for as many more messages.
    Cooldown,
    /// The entry cannot activate until the chat is that long.
    Delay,
}

impl Timer {
    /// For how many messages the entry asks this timer to run, zero when it
    /// asks for none.
    fn messages(self, entry: &Entry) -> usize {
        match self {
            Self::Sticky => entry.sticky,
            Self::Cooldown => entry.cooldown,
            Self::Delay => entry.delay,
        }
    }
}

/// A timer the chat header keeps. A delay is kept nowhere: `#checkDelayEffect`
/// reads it off the entry and the chat's length each turn.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Kept {
    Sticky,
    Cooldown,
}

impl Kept {
    /// Sticky first, as `checkTimedEffects` walks them: an ended sticky starts
    /// a cooldown that the cooldown walk then sees.
    const ALL: [Self; 2] = [Self::Sticky, Self::Cooldown];

    /// The key `chat_metadata.timedWorldInfo` holds the timer under.
    fn key(self) -> &'static str {
        match self {
            Self::Sticky => "sticky",
            Self::Cooldown => "cooldown",
        }
    }

    fn timer(self) -> Timer {
        match self {
            Self::Sticky => Timer::Sticky,
            Self::Cooldown => Timer::Cooldown,
        }
    }

    /// The timer `name` names, `isValidEffectType` without its `delay`, which
    /// the header keeps nothing for.
    fn named(name: &str) -> Option<Self> {
        match name.trim().to_lowercase().as_str() {
            "sticky" => Some(Self::Sticky),
            "cooldown" => Some(Self::Cooldown),
            _ => None,
        }
    }
}

/// How long the timer `name` still has to run for `entry` of `book`: the
/// message count it ends at, or `None` when `stored` keeps none.
///
/// `stored` is the chat's own `chat_metadata.timedWorldInfo`. This is
/// `getEffectMetadata` with no activation pass around it, which is what
/// `/wi-get-timed-effect` asks. The timer is named by the same key and hashed
/// over the same fields the pass uses, so the pass reads back what a script
/// wrote and a script reads back what the pass wrote.
pub(crate) fn kept(stored: &Value, book: &str, entry: &Entry, name: &str) -> Option<usize> {
    let kept = Kept::named(name)?;
    let weighed = Weighed::new(book, entry);
    let held = ensured_of(stored);
    let found = effect(held.get(kept.key())?.get(weighed.key())?)?;
    (found.hash == weighed.hash()).then_some(found.end)
}

/// `chat_metadata.timedWorldInfo` with the timer `name` started or dropped for
/// `entry` of `book`, `setTimedEffect`. The entry's own count says how long it
/// runs, and `messages` is how long the chat is, which the timer counts from.
/// `None` when `name` names no timer the chat keeps.
pub(crate) fn set_kept(
    stored: &Value,
    book: &str,
    entry: &Entry,
    name: &str,
    on: bool,
    messages: usize,
) -> Option<Value> {
    let kept = Kept::named(name)?;
    let weighed = Weighed::new(book, entry);
    let mut timed = Timed {
        messages,
        stored: ensured_of(stored),
        running: Vec::new(),
    };
    timed.map(kept).shift_remove(&weighed.key());
    if on {
        timed.store(kept, &weighed, true);
    }
    Some(Value::Object(timed.stored))
}

/// An entry the pass weighs, with the book it came from and the hash a stored
/// timer names it by.
pub(super) struct Weighed<'a> {
    pub(super) book: &'a str,
    pub(super) entry: &'a Entry,
    /// `entry.hash`. SillyTavern hashes `JSON.stringify(entry)` with its own
    /// string hash, which this cannot reproduce; the number only has to stay
    /// the same for an entry nobody has edited and change for one somebody
    /// has. Worked out only once a timer asks for it.
    hash: OnceCell<u32>,
}

impl<'a> Weighed<'a> {
    pub(super) fn new(book: &'a str, entry: &'a Entry) -> Self {
        Self {
            book,
            entry,
            hash: OnceCell::new(),
        }
    }

    /// `entry.hash`.
    pub(super) fn hash(&self) -> u32 {
        *self.hash.get_or_init(|| {
            let mut digest = crc32fast::Hasher::new();
            digest.update(self.book.as_bytes());
            digest.update(&serde_json::to_vec(self.entry).unwrap_or_default());
            digest.finalize()
        })
    }

    /// `#getEntryKey`: `${entry.world}.${entry.uid}`.
    pub(super) fn key(&self) -> String {
        format!("{}.{}", self.book, self.entry.uid)
    }
}

/// One stored timer, `WITimedEffect`.
#[derive(Clone, Copy)]
struct Effect {
    hash: u32,
    /// How long the chat was when the timer started.
    start: usize,
    /// How long the chat has to be for the timer to have run out.
    end: usize,
    /// Whether the timer survives a turn the chat has not grown over.
    protected: bool,
}

/// The timers of one chat: which are running this turn, and what the chat
/// header holds once the turn is over.
pub(super) struct Timed {
    /// `chat.length`: how many messages the chat holds.
    messages: usize,
    /// `chat_metadata.timedWorldInfo`, one object per [`Kept`] timer.
    stored: Map<String, Value>,
    /// The timers running this turn, by the hash of the entry they hold.
    running: Vec<(Timer, u32)>,
}

impl Timed {
    /// Reads the timers out of the chat header, drops the ones the chat has
    /// outrun or that no longer fit their entry, and notes which are running
    /// for this turn, as `checkTimedEffects` does.
    pub(super) fn read(header: &Value, weighed: &[Weighed<'_>], messages: usize) -> Self {
        let mut timed = Self {
            messages,
            stored: ensured(header),
            running: Vec::new(),
        };
        for kept in Kept::ALL {
            timed.check(kept, weighed);
        }
        timed.delays(weighed);
        timed
    }

    /// Whether `timer` is running for the entry, `isEffectActive`.
    pub(super) fn running(&self, timer: Timer, weighed: &Weighed<'_>) -> bool {
        self.running
            .iter()
            .any(|(held, hash)| *held == timer && *hash == weighed.hash())
    }

    /// Starts the sticky and cooldown timers of the entries the turn
    /// activated, `setTimedEffects`. An entry whose timer is stored already
    /// keeps the stored one, so a sticky entry does not restart its own timer
    /// every turn.
    pub(super) fn start<'a>(&mut self, activated: impl Iterator<Item = &'a Weighed<'a>>) {
        for weighed in activated {
            for kept in Kept::ALL {
                if !self.map(kept).contains_key(&weighed.key()) {
                    self.store(kept, weighed, false);
                }
            }
        }
    }

    /// Writes the timers back into the chat header, under the keys
    /// SillyTavern reads them from.
    pub(super) fn write(self, header: &mut Value) {
        if !header.is_object() {
            *header = json!({});
        }
        if !header[METADATA].is_object() {
            header[METADATA] = json!({});
        }
        header[METADATA][TIMED] = Value::Object(self.stored);
    }

    /// `#checkTimedEffectOfType`: walks one timer's stored effects, dropping
    /// each that the chat has outrun, that no entry answers to any more, or
    /// whose entry no longer asks for the timer.
    fn check(&mut self, kept: Kept, weighed: &[Weighed<'_>]) {
        for (name, effect) in self.effects(kept) {
            let found = weighed.iter().find(|weighed| weighed.hash() == effect.hash);
            if self.messages <= effect.start && !effect.protected {
                self.map(kept).remove(&name);
                continue;
            }
            let Some(found) = found else {
                if self.messages >= effect.end {
                    self.map(kept).remove(&name);
                }
                continue;
            };
            if kept.timer().messages(found.entry) == 0 {
                self.map(kept).remove(&name);
                continue;
            }
            if self.messages >= effect.end {
                self.map(kept).remove(&name);
                self.ended(kept, found);
                continue;
            }
            self.running.push((kept.timer(), effect.hash));
        }
    }

    /// `#onEnded`: an ended sticky puts its entry on cooldown right away, so
    /// that the entry cannot win its next turn on the strength of the sticky
    /// it just lost. That cooldown is protected, so that the turn which
    /// started it does not drop it again for a chat that has not grown.
    fn ended(&mut self, kept: Kept, weighed: &Weighed<'_>) {
        if kept == Kept::Sticky && weighed.entry.cooldown > 0 {
            self.store(Kept::Cooldown, weighed, true);
            self.running.push((Timer::Cooldown, weighed.hash()));
        }
    }

    /// `#checkDelayEffect`: an entry with a delay is held back until the chat
    /// is that long.
    fn delays(&mut self, weighed: &[Weighed<'_>]) {
        for weighed in weighed {
            if weighed.entry.delay > 0 && self.messages < weighed.entry.delay {
                self.running.push((Timer::Delay, weighed.hash()));
            }
        }
    }

    /// `#getEntryTimedEffect`, stored under the entry's key.
    fn store(&mut self, kept: Kept, weighed: &Weighed<'_>, protected: bool) {
        let messages = kept.timer().messages(weighed.entry);
        if messages == 0 {
            return;
        }
        let effect = Effect {
            hash: weighed.hash(),
            start: self.messages,
            end: self.messages + messages,
            protected,
        };
        self.map(kept).insert(weighed.key(), fields(effect));
    }

    /// One timer's stored effects, read out so that the walk over them may
    /// store and drop effects as it goes.
    fn effects(&self, kept: Kept) -> Vec<(String, Effect)> {
        self.stored
            .get(kept.key())
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .filter_map(|(name, value)| Some((name.clone(), effect(value)?)))
            .collect()
    }

    fn map(&mut self, kept: Kept) -> &mut Map<String, Value> {
        self.stored
            .entry(kept.key())
            .or_insert_with(|| json!({}))
            .as_object_mut()
            .expect("a stored timer holds an object")
    }
}

/// `#ensureChatMetadata`: the stored timers with an object under each key and
/// every value that is not an object dropped, so that a hand-written chat file
/// reads as far as it can.
fn ensured(header: &Value) -> Map<String, Value> {
    ensured_of(&header[METADATA][TIMED])
}

/// The same, over `chat_metadata.timedWorldInfo` itself.
fn ensured_of(held: &Value) -> Map<String, Value> {
    Kept::ALL
        .into_iter()
        .map(|kept| {
            let kept_effects = held[kept.key()]
                .as_object()
                .map(|effects| {
                    effects
                        .iter()
                        .filter(|(_, value)| value.is_object())
                        .map(|(name, value)| (name.clone(), value.clone()))
                        .collect()
                })
                .unwrap_or_default();
            (kept.key().to_owned(), Value::Object(kept_effects))
        })
        .collect()
}

fn effect(value: &Value) -> Option<Effect> {
    Some(Effect {
        hash: u32::try_from(value["hash"].as_u64()?).ok()?,
        start: usize::try_from(value["start"].as_u64().unwrap_or_default()).ok()?,
        end: usize::try_from(value["end"].as_u64().unwrap_or_default()).ok()?,
        protected: value["protected"].as_bool().unwrap_or_default(),
    })
}

fn fields(effect: Effect) -> Value {
    json!({
        "hash": effect.hash,
        "start": effect.start,
        "end": effect.end,
        "protected": effect.protected,
    })
}
