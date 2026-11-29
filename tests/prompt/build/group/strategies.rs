//! Who speaks when the group picks for itself, one activation strategy at a
//! time.

use super::*;

/// The members a word of the activation text names speak, one per word,
/// skipping the member who is banned from speaking twice.
#[test]
fn natural_order_speaks_the_members_the_text_names() {
    run(&[
        Case {
            label: "a first name",
            seed: 1,
            ask: Ask {
                input: "Ada, are you there?",
                ..base(&SILENT)
            },
            expected: &["ada.png"],
        },
        Case {
            label: "a name in another case",
            seed: 1,
            ask: Ask {
                input: "ADA!",
                ..base(&SILENT)
            },
            expected: &["ada.png"],
        },
        Case {
            label: "a word of a longer name",
            seed: 1,
            ask: Ask {
                input: "hello lovelace",
                ..base(&SILENT)
            },
            expected: &["ada.png"],
        },
        Case {
            label: "two members, in the order named",
            seed: 1,
            ask: Ask {
                input: "Grace, ask Ada.",
                ..base(&SILENT)
            },
            expected: &["grace.png", "ada.png"],
        },
        Case {
            label: "a name inside a longer word names nobody, so one is drawn",
            seed: 1,
            ask: Ask {
                input: "Adagio, anyone?",
                ..base(&SILENT)
            },
            expected: &["alan.png"],
        },
        Case {
            label: "no name at all, so one is drawn",
            seed: 1,
            ask: Ask {
                input: "Hello there.",
                ..base(&SILENT)
            },
            expected: &["alan.png"],
        },
        Case {
            label: "the text of the last message, with nobody speaking twice",
            seed: 1,
            ask: Ask {
                chat: &ADA_SPOKE,
                ..base(&SILENT)
            },
            expected: &["alan.png"],
        },
        Case {
            label: "the text of the last message, self responses allowed",
            seed: 1,
            ask: Ask {
                allow_self_responses: true,
                chat: &ADA_SPOKE,
                ..base(&SILENT)
            },
            expected: &["ada.png"],
        },
        Case {
            label: "a system message leaves no text to read",
            seed: 1,
            ask: Ask {
                chat: &NOTED,
                ..base(&SILENT)
            },
            expected: &["alan.png"],
        },
    ]);
}

/// Each member speaks when their talkativeness beats a roll, in shuffled
/// order, and where nobody does one of the chatty members speaks.
#[test]
fn natural_order_rolls_talkativeness_for_each_member() {
    run(&[
        Case {
            label: "always talkative",
            seed: 1,
            ask: Ask { ..base(&TALKERS) },
            expected: &["ada.png", "alan.png", "grace.png"],
        },
        Case {
            label: "never talkative",
            seed: 1,
            ask: Ask { ..base(&SILENT) },
            expected: &["alan.png"],
        },
        Case {
            label: "mixed talkativeness",
            seed: 1,
            ask: Ask { ..base(&MIXED) },
            expected: &["ada.png"],
        },
        Case {
            label: "mixed talkativeness, another seed",
            seed: 3,
            ask: Ask { ..base(&MIXED) },
            expected: &["grace.png", "ada.png"],
        },
        Case {
            label: "the fallback picks only among the chatty",
            seed: 5,
            ask: Ask {
                ..base(&ONE_CHATTY)
            },
            expected: &["grace.png"],
        },
        Case {
            label: "the member kept quiet is rolled for nobody",
            seed: 1,
            ask: Ask {
                chat: &ADA_SPOKE,
                ..base(&MIXED)
            },
            expected: &["grace.png"],
        },
        Case {
            label: "the member kept quiet is rolled for nobody, another seed",
            seed: 4,
            ask: Ask {
                chat: &ADA_SPOKE,
                ..base(&MIXED)
            },
            expected: &["grace.png"],
        },
        Case {
            label: "the member kept quiet counts as chatty for nobody",
            seed: 2,
            ask: Ask {
                chat: &ADA_SPOKE,
                ..base(&ONE_TALKER)
            },
            expected: &["grace.png"],
        },
    ]);
}

/// A member does not answer their own message unless the group allows self
/// responses.
#[test]
fn natural_order_keeps_the_last_speaker_quiet() {
    run(&[
        Case {
            label: "the member who spoke last stays quiet",
            seed: 1,
            ask: Ask {
                chat: &ADA_SPOKE,
                ..base(&TALKERS)
            },
            expected: &["alan.png", "grace.png"],
        },
        Case {
            label: "self responses let them speak again",
            seed: 1,
            ask: Ask {
                allow_self_responses: true,
                chat: &ADA_SPOKE,
                ..base(&TALKERS)
            },
            expected: &["ada.png", "alan.png", "grace.png"],
        },
        Case {
            label: "the user's own message bans nobody",
            seed: 1,
            ask: Ask {
                chat: &ASKED,
                ..base(&TALKERS)
            },
            expected: &["ada.png", "alan.png", "grace.png"],
        },
        Case {
            label: "the user's new text bans nobody",
            seed: 1,
            ask: Ask {
                chat: &ADA_SPOKE,
                input: "Go on.",
                ..base(&TALKERS)
            },
            expected: &["ada.png", "alan.png", "grace.png"],
        },
        Case {
            label: "auto mode reads the last message, so the speaker stays quiet",
            seed: 1,
            ask: Ask {
                chat: &ADA_SPOKE,
                input: "Go on.",
                auto: true,
                ..base(&TALKERS)
            },
            expected: &["alan.png", "grace.png"],
        },
    ]);
}

/// The list order speaks the whole group, each member once, in the group's own
/// order.
#[test]
fn list_order_speaks_every_member_that_is_not_muted() {
    run(&[
        Case {
            label: "every member",
            seed: 1,
            ask: Ask {
                activation: Some(Activation::List),
                ..base(&TALKERS)
            },
            expected: &["ada.png", "grace.png", "alan.png"],
        },
        Case {
            label: "a muted member stays silent",
            seed: 1,
            ask: Ask {
                activation: Some(Activation::List),
                muted: &["grace.png"],
                ..base(&TALKERS)
            },
            expected: &["ada.png", "alan.png"],
        },
        Case {
            label: "every member muted",
            seed: 1,
            ask: Ask {
                activation: Some(Activation::List),
                muted: &["ada.png", "grace.png", "alan.png"],
                ..base(&TALKERS)
            },
            expected: &[],
        },
        Case {
            label: "the same card twice speaks once",
            seed: 1,
            ask: Ask {
                activation: Some(Activation::List),
                ..base(&DOUBLED)
            },
            expected: &["ada.png", "grace.png"],
        },
    ]);
}

/// The manual order draws one member, and leaves the turn to the user when the
/// user has just written something.
#[test]
fn manual_order_speaks_one_member_only_while_the_user_is_silent() {
    run(&[
        Case {
            label: "the user wrote nothing",
            seed: 1,
            ask: Ask {
                activation: Some(Activation::Manual),
                ..base(&TALKERS)
            },
            expected: &["ada.png"],
        },
        Case {
            label: "the user wrote something",
            seed: 1,
            ask: Ask {
                activation: Some(Activation::Manual),
                input: "Hello.",
                ..base(&TALKERS)
            },
            expected: &[],
        },
        Case {
            label: "auto mode counts as silence",
            seed: 1,
            ask: Ask {
                activation: Some(Activation::Manual),
                input: "Hello.",
                auto: true,
                ..base(&TALKERS)
            },
            expected: &["ada.png"],
        },
        Case {
            label: "the muted are never drawn",
            seed: 1,
            ask: Ask {
                activation: Some(Activation::Manual),
                muted: &["grace.png", "alan.png"],
                ..base(&TALKERS)
            },
            expected: &["ada.png"],
        },
    ]);
}

/// The pooled order draws one member who has not spoken since the user last
/// did, and once everyone has, one other than the member who spoke last.
#[test]
fn pooled_order_speaks_whoever_has_not_spoken_since_the_user() {
    run(&[
        Case {
            label: "nobody has spoken yet",
            seed: 1,
            ask: Ask {
                activation: Some(Activation::Pooled),
                chat: &ASKED,
                ..base(&TALKERS)
            },
            expected: &["grace.png"],
        },
        Case {
            label: "one member has spoken",
            seed: 1,
            ask: Ask {
                activation: Some(Activation::Pooled),
                chat: &ASKED_THEN_ADA,
                ..base(&TALKERS)
            },
            expected: &["alan.png"],
        },
        Case {
            label: "everyone has spoken",
            seed: 1,
            ask: Ask {
                activation: Some(Activation::Pooled),
                chat: &EVERYONE_SPOKE,
                ..base(&TALKERS)
            },
            expected: &["grace.png"],
        },
        Case {
            label: "everyone has spoken, another seed",
            seed: 3,
            ask: Ask {
                activation: Some(Activation::Pooled),
                chat: &EVERYONE_SPOKE,
                ..base(&TALKERS)
            },
            expected: &["ada.png"],
        },
        Case {
            label: "everyone has spoken, a third seed",
            seed: 6,
            ask: Ask {
                activation: Some(Activation::Pooled),
                chat: &EVERYONE_SPOKE,
                ..base(&TALKERS)
            },
            expected: &["grace.png"],
        },
        Case {
            label: "the user's new text fills the pool again",
            seed: 1,
            ask: Ask {
                activation: Some(Activation::Pooled),
                chat: &EVERYONE_SPOKE,
                input: "Go on.",
                ..base(&TALKERS)
            },
            expected: &["grace.png"],
        },
        Case {
            label: "a narrated message is nobody speaking",
            seed: 1,
            ask: Ask {
                activation: Some(Activation::Pooled),
                chat: &ADA_THEN_NARRATED,
                ..base(&TALKERS)
            },
            expected: &["alan.png"],
        },
        Case {
            label: "the only member speaks again",
            seed: 1,
            ask: Ask {
                activation: Some(Activation::Pooled),
                chat: &ASKED_THEN_ADA,
                ..base(&ALONE)
            },
            expected: &["ada.png"],
        },
    ]);
}

/// A strategy taverne does not know calls on nobody.
#[test]
fn an_unknown_strategy_keeps_the_group_quiet() {
    run(&[
        Case {
            label: "with nothing written",
            seed: 1,
            ask: Ask {
                activation: None,
                ..base(&TALKERS)
            },
            expected: &[],
        },
        Case {
            label: "with the user writing",
            seed: 1,
            ask: Ask {
                activation: None,
                input: "Hello.",
                ..base(&TALKERS)
            },
            expected: &[],
        },
    ]);
}
