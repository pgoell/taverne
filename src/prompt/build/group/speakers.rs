//! Who speaks next in a group chat, and in what order: the choice
//! `generateGroupWrapper` makes between `activateSwipe`,
//! `activateImpersonate`, `activateListOrder`, `activatePooledOrder` and
//! `activateNaturalOrder` in SillyTavern's `public/scripts/group-chats.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/group-chats.js#L945>).
//!
//! SillyTavern looks every avatar up in the characters it has loaded and drops
//! the ones it cannot find, so a member whose card is gone never speaks. Here
//! the members are that lookup: [`Ask::members`] holds the group's members
//! whose cards taverne has, in the group's own order, and an avatar outside it
//! is a card that is gone.

use crate::store::chats::Activation;

/// A group member whose card taverne has.
#[derive(Clone, Copy, Debug)]
pub struct Member<'a> {
    /// The card file the group lists the member by, `original_avatar` in the
    /// chat.
    pub avatar: &'a str,
    pub name: &'a str,
    /// How often the member speaks unasked, from 0 to 1: the card's
    /// `extensions.talkativeness`, or `talkativeness_default` where the card
    /// gives none.
    pub talkativeness: f64,
}

/// One message of the chat, as the choice reads it.
#[derive(Clone, Copy, Debug)]
pub struct Said<'a> {
    pub is_user: bool,
    pub is_system: bool,
    /// `extra.type === 'narrator'`: a message no member spoke.
    pub is_narrator: bool,
    pub name: &'a str,
    /// The card file the message was spoken under, `original_avatar`, which
    /// messages written before the group chat existed lack.
    pub avatar: Option<&'a str>,
    pub text: &'a str,
}

impl<'a> Said<'a> {
    /// The member this message speaks for.
    fn speaker(&self) -> Option<&'a str> {
        self.avatar.filter(|avatar| !avatar.is_empty())
    }

    /// Whether `activateSwipe` passes this message over while it looks back
    /// for the member who spoke last.
    fn passed_over(&self, allow_system: bool) -> bool {
        self.is_user || (!allow_system && self.is_system) || self.is_narrator
    }
}

/// What the turn asks of the group, SillyTavern's generation `type`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Turn {
    /// A new message.
    #[default]
    Normal,
    /// Another take on the last message.
    Swipe,
    /// More of the last message.
    Continue,
    /// A message written as the user.
    Impersonate,
    /// A message the chat does not show.
    Quiet,
}

/// Everything the choice reads.
#[derive(Clone, Copy, Debug)]
pub struct Ask<'a> {
    /// `None` for a strategy taverne does not know, under which no member
    /// speaks of their own accord.
    pub activation: Option<Activation>,
    /// The group's members whose cards taverne has, in the group's order.
    pub members: &'a [Member<'a>],
    /// The muted members, `disabled_members`, by card file.
    pub muted: &'a [&'a str],
    pub allow_self_responses: bool,
    /// The chat so far, oldest first.
    pub chat: &'a [Said<'a>],
    /// The text the user has just written, empty where there is none.
    pub input: &'a str,
    /// Whether auto mode asked for this turn rather than the user.
    pub auto: bool,
    pub turn: Turn,
    /// The member the caller picks, `force_chid`, who speaks whatever else
    /// holds.
    pub forced: Option<&'a str>,
}

impl<'a> Ask<'a> {
    /// Whether the user has written something for this turn, `isUserInput`.
    fn by_user(&self) -> bool {
        !self.input.is_empty() && !self.auto
    }

    /// The text the members react to, `activationText`.
    fn activation_text(&self) -> &'a str {
        if self.by_user() {
            return self.input;
        }
        match self.chat.last() {
            Some(last) if !last.is_system => last.text,
            _ => "",
        }
    }

    /// The members who are not muted, `enabledMembers`.
    fn enabled(&self) -> Vec<&'a Member<'a>> {
        self.members
            .iter()
            .filter(|member| !self.muted.contains(&member.avatar))
            .collect()
    }

    /// The name that may not speak again, `bannedUser`.
    fn banned(&self) -> Option<&'a str> {
        match self.chat.last() {
            Some(last) if !self.by_user() && !last.is_user && !self.allow_self_responses => {
                Some(last.name)
            }
            _ => None,
        }
    }

    /// The members who have spoken since the user last did, `spokenSinceUser`.
    fn spoken_since_user(&self) -> Vec<&'a str> {
        if self.by_user() {
            return Vec::new();
        }
        self.chat
            .iter()
            .rev()
            .take_while(|said| !said.is_user)
            .filter(|said| !said.is_system && !said.is_narrator)
            .filter_map(Said::speaker)
            .collect()
    }
}

/// A stand-in for `Math.random`, seeded so a choice can be replayed.
#[derive(Clone, Debug)]
pub struct Dice {
    state: u64,
}

impl Dice {
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// The next roll, from 0 up to but not including 1.
    fn roll(&mut self) -> f64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.state;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^= mixed >> 31;
        (mixed >> 11) as f64 / (1u64 << 53) as f64
    }

    /// An index into something `len` long, `Math.floor(Math.random() * len)`,
    /// which rolls even for nothing to index into.
    fn index(&mut self, len: usize) -> usize {
        (self.roll() * len as f64) as usize
    }
}

/// The members who speak this turn, by card file, in the order they speak:
/// `activatedMembers` as `generateGroupWrapper` fills it. Empty means nobody
/// answers, which for [`Turn::Swipe`] and [`Turn::Continue`] is SillyTavern's
/// "deleted group member swiped".
pub fn pick(ask: &Ask<'_>, dice: &mut Dice) -> Vec<String> {
    if let Some(forced) = ask.forced {
        return vec![forced.to_owned()];
    }
    let picked = match ask.turn {
        Turn::Quiet => quiet(ask, dice),
        Turn::Swipe | Turn::Continue => swipe(ask, dice, false),
        Turn::Impersonate => impersonate(ask, dice),
        Turn::Normal => by_strategy(ask, dice),
    };
    picked.into_iter().map(str::to_owned).collect()
}

/// Whoever the group's activation strategy calls on.
fn by_strategy<'a>(ask: &Ask<'a>, dice: &mut Dice) -> Vec<&'a str> {
    let enabled = ask.enabled();
    match ask.activation {
        Some(Activation::Natural) => natural(ask, enabled, dice),
        Some(Activation::List) => unique(avatars(&enabled)),
        Some(Activation::Pooled) => pooled(ask, &enabled, dice),
        Some(Activation::Manual) if !ask.by_user() => first(&shuffle(enabled, dice)),
        Some(Activation::Manual) | None => Vec::new(),
    }
}

/// `activateNaturalOrder`: the members the text names, then each one the dice
/// let through, and one at random where that leaves nobody.
fn natural<'a>(ask: &Ask<'a>, enabled: Vec<&'a Member<'a>>, dice: &mut Dice) -> Vec<&'a str> {
    let banned = ask.banned();
    let mut picked = mentioned(ask.activation_text(), &enabled, banned);
    let mut chatty = Vec::new();
    for member in shuffle(enabled.clone(), dice) {
        if Some(member.name) == banned {
            continue;
        }
        if member.talkativeness >= dice.roll() {
            picked.push(member.avatar);
        }
        if member.talkativeness > 0.0 {
            chatty.push(member.avatar);
        }
    }
    if picked.is_empty() {
        let pool = if chatty.is_empty() {
            avatars(&enabled)
        } else {
            chatty
        };
        picked.extend(pool.get(dice.index(pool.len())));
    }
    unique(picked)
}

/// The first member each word of the text names, skipping the banned one.
fn mentioned<'a>(text: &str, members: &[&'a Member<'a>], banned: Option<&str>) -> Vec<&'a str> {
    let mut picked = Vec::new();
    if text.is_empty() {
        return picked;
    }
    for word in words(text) {
        let named = members
            .iter()
            .filter(|member| Some(member.name) != banned)
            .find(|member| words(member.name).any(|part| part.eq_ignore_ascii_case(word)));
        if let Some(member) = named {
            picked.push(member.avatar);
        }
    }
    picked
}

/// The words of a text, `extractAllWords`: the runs of `\w`, which in
/// JavaScript is ASCII alone
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/utils.js#L1356>).
/// Words are compared without case rather than lowercased, which for ASCII
/// comes to the same.
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|letter: char| !(letter.is_ascii_alphanumeric() || letter == '_'))
        .filter(|word| !word.is_empty())
}

/// `activatePooledOrder`: one member who has not spoken since the user did,
/// or, where everyone has, one other than the member who spoke last.
fn pooled<'a>(ask: &Ask<'a>, enabled: &[&'a Member<'a>], dice: &mut Dice) -> Vec<&'a str> {
    let spoken = ask.spoken_since_user();
    let silent: Vec<&'a str> = avatars(enabled)
        .into_iter()
        .filter(|avatar| !spoken.contains(avatar))
        .collect();
    let pool = if silent.is_empty() {
        let spoke_last = ask
            .chat
            .last()
            .filter(|last| enabled.len() > 1 && !last.is_user)
            .and_then(Said::speaker);
        avatars(enabled)
            .into_iter()
            .filter(|avatar| Some(*avatar) != spoke_last)
            .collect()
    } else {
        silent
    };
    pool.get(dice.index(pool.len()))
        .copied()
        .into_iter()
        .collect()
}

/// `activateSwipe`: whoever spoke the message being swiped.
fn swipe<'a>(ask: &Ask<'a>, dice: &mut Dice, allow_system: bool) -> Vec<&'a str> {
    let Some(last) = ask.chat.last() else {
        return Vec::new();
    };
    let mut picked = Vec::new();
    if last.passed_over(allow_system) {
        let spoke_last = ask
            .chat
            .iter()
            .rev()
            .filter(|said| !said.passed_over(allow_system))
            .find_map(Said::speaker);
        match spoke_last {
            Some(avatar) => picked.push(avatar),
            None => picked.extend(first(&shuffle(ask.members.iter().collect(), dice))),
        }
    }
    match last.speaker() {
        Some(avatar) => picked.push(avatar),
        None => picked.extend(
            ask.members
                .iter()
                .find(|member| member.name == last.name)
                .map(|member| member.avatar),
        ),
    }
    known(ask, picked)
}

/// `activateImpersonate`: any member, muted or not.
fn impersonate<'a>(ask: &Ask<'a>, dice: &mut Dice) -> Vec<&'a str> {
    let index = dice.index(ask.members.len());
    ask.members
        .get(index)
        .map(|member| member.avatar)
        .into_iter()
        .collect()
}

/// Whoever swipes a quiet message, where nobody does the first member.
fn quiet<'a>(ask: &Ask<'a>, dice: &mut Dice) -> Vec<&'a str> {
    let mut picked = swipe(ask, dice, true);
    picked.truncate(1);
    if picked.is_empty() {
        picked.extend(ask.members.first().map(|member| member.avatar));
    }
    picked
}

/// The members among the picked avatars, in the order picked: SillyTavern's
/// look-up of each avatar among the characters it has loaded.
fn known<'a>(ask: &Ask<'a>, picked: Vec<&'a str>) -> Vec<&'a str> {
    picked
        .into_iter()
        .filter(|avatar| ask.members.iter().any(|member| member.avatar == *avatar))
        .collect()
}

/// `shuffle`, which runs SillyTavern's own Fisher-Yates and so rolls the dice
/// once per item
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/utils.js#L384>).
fn shuffle<T>(mut items: Vec<T>, dice: &mut Dice) -> Vec<T> {
    let mut left = items.len();
    while left != 0 {
        let drawn = dice.index(left);
        left -= 1;
        items.swap(left, drawn);
    }
    items
}

fn avatars<'a>(members: &[&'a Member<'a>]) -> Vec<&'a str> {
    members.iter().map(|member| member.avatar).collect()
}

fn first<'a>(members: &[&'a Member<'a>]) -> Vec<&'a str> {
    members
        .first()
        .map(|member| member.avatar)
        .into_iter()
        .collect()
}

/// `onlyUnique`: the first of each avatar, in the order given.
fn unique<'a>(avatars: Vec<&'a str>) -> Vec<&'a str> {
    let mut seen: Vec<&'a str> = Vec::with_capacity(avatars.len());
    for avatar in avatars {
        if !seen.contains(&avatar) {
            seen.push(avatar);
        }
    }
    seen
}
