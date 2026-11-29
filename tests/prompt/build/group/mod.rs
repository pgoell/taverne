//! What a group chat asks of a prompt, and of its members.
//!
//! Below are the cast every speaker case draws on and the turn each one
//! starts from. Every case was run through SillyTavern 1.19.0's own
//! `generateGroupWrapper`, `activateSwipe`, `activateImpersonate`,
//! `activateListOrder`, `activatePooledOrder` and `activateNaturalOrder`,
//! with `Math.random` replaced by the same seeded rolls `Dice` gives, and the
//! members it named are what each case expects.

mod chat_completion;
mod strategies;
mod text_completion;
mod turns;

use taverne::prompt::build::group::speakers::{Ask, Dice, Member, Said, Turn, pick};
use taverne::store::chats::Activation;

const fn member(avatar: &'static str, name: &'static str, talkativeness: f64) -> Member<'static> {
    Member {
        avatar,
        name,
        talkativeness,
    }
}

/// A message a member spoke, under the card it was spoken as where the
/// message names one.
const fn spoke(
    avatar: Option<&'static str>,
    name: &'static str,
    text: &'static str,
) -> Said<'static> {
    Said {
        is_user: false,
        is_system: false,
        is_narrator: false,
        name,
        avatar,
        text,
    }
}

const fn asked(name: &'static str, text: &'static str) -> Said<'static> {
    Said {
        is_user: true,
        is_system: false,
        is_narrator: false,
        name,
        avatar: None,
        text,
    }
}

/// A message the narrator spoke, under a member's card where it has one.
const fn narrated(
    avatar: Option<&'static str>,
    name: &'static str,
    text: &'static str,
) -> Said<'static> {
    Said {
        is_user: false,
        is_system: false,
        is_narrator: true,
        name,
        avatar,
        text,
    }
}

const fn noted(text: &'static str) -> Said<'static> {
    Said {
        is_user: false,
        is_system: true,
        is_narrator: false,
        name: "System",
        avatar: None,
        text,
    }
}

const TALKERS: [Member; 3] = [
    member("ada.png", "Ada Lovelace", 1.0),
    member("grace.png", "Grace Hopper", 1.0),
    member("alan.png", "Alan Turing", 1.0),
];

const SILENT: [Member; 3] = [
    member("ada.png", "Ada Lovelace", 0.0),
    member("grace.png", "Grace Hopper", 0.0),
    member("alan.png", "Alan Turing", 0.0),
];

const MIXED: [Member; 3] = [
    member("ada.png", "Ada Lovelace", 1.0),
    member("grace.png", "Grace Hopper", 0.5),
    member("alan.png", "Alan Turing", 0.0),
];

const ONE_CHATTY: [Member; 3] = [
    member("ada.png", "Ada Lovelace", 0.0),
    member("grace.png", "Grace Hopper", 0.2),
    member("alan.png", "Alan Turing", 0.0),
];

const DOUBLED: [Member; 3] = [
    member("ada.png", "Ada Lovelace", 1.0),
    member("grace.png", "Grace Hopper", 1.0),
    member("ada.png", "Ada Lovelace", 1.0),
];

const ONE_TALKER: [Member; 3] = [
    member("ada.png", "Ada Lovelace", 1.0),
    member("grace.png", "Grace Hopper", 0.0),
    member("alan.png", "Alan Turing", 0.0),
];

const ALONE: [Member; 1] = [member("ada.png", "Ada Lovelace", 1.0)];

const EMPTY: [Said; 0] = [];

const ASKED: [Said; 1] = [asked("Mia", "Good morning.")];

const ADA_SPOKE: [Said; 1] = [spoke(Some("ada.png"), "Ada Lovelace", "Ada, hello.")];

const GRACE_SPOKE: [Said; 1] = [spoke(Some("grace.png"), "Grace Hopper", "Quite so.")];

const ASKED_THEN_ADA: [Said; 2] = [
    asked("Mia", "Good morning."),
    spoke(Some("ada.png"), "Ada Lovelace", "Morning."),
];

const EVERYONE_SPOKE: [Said; 4] = [
    asked("Mia", "Good morning."),
    spoke(Some("ada.png"), "Ada Lovelace", "Morning."),
    spoke(Some("grace.png"), "Grace Hopper", "Morning."),
    spoke(Some("alan.png"), "Alan Turing", "Morning."),
];

const ADA_THEN_NARRATED: [Said; 3] = [
    asked("Mia", "Good morning."),
    spoke(Some("ada.png"), "Ada Lovelace", "Morning."),
    narrated(None, "System", "The sun rises."),
];

const ADA_THEN_NOTED: [Said; 2] = [
    spoke(Some("ada.png"), "Ada Lovelace", "Morning."),
    noted("Chat cleared."),
];

const NOTED: [Said; 1] = [noted("Ada Lovelace has joined.")];

const ADA_THEN_HER_NARRATION: [Said; 2] = [
    spoke(Some("ada.png"), "Ada Lovelace", "Morning."),
    narrated(Some("ada.png"), "Ada Lovelace", "She leaves."),
];

const GRACE_THEN_NAMESAKE: [Said; 2] = [
    spoke(Some("grace.png"), "Grace Hopper", "Morning."),
    asked("Ada Lovelace", "Morning!"),
];

const UNMARKED: [Said; 1] = [spoke(None, "Ada Lovelace", "Morning.")];

const DELETED_SPOKE: [Said; 1] = [spoke(Some("zoe.png"), "Zoe Zapp", "Morning.")];

/// What a turn asks of the group, and the members that answer.
struct Case<'a> {
    label: &'a str,
    seed: u64,
    ask: Ask<'a>,
    expected: &'a [&'a str],
}

/// The turn every case starts from: a group on natural activation with nobody
/// muted, no self responses, an empty chat, nothing written, nobody forced,
/// and a new message to write.
fn base(members: &'static [Member<'static>]) -> Ask<'static> {
    Ask {
        activation: Some(Activation::Natural),
        members,
        muted: &[],
        allow_self_responses: false,
        chat: &EMPTY,
        input: "",
        auto: false,
        turn: Turn::Normal,
        forced: None,
    }
}

fn run(cases: &[Case<'_>]) {
    for case in cases {
        let spoke = pick(&case.ask, &mut Dice::new(case.seed));
        assert_eq!(spoke, case.expected, "{}", case.label);
    }
}
