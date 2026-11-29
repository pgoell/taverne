//! Who speaks when the turn, rather than the strategy, names them.

use super::*;

/// A swipe or a continue goes back to the member whose message it is, muted or
/// not, and nobody at all once that member is gone.
#[test]
fn a_swipe_speaks_whoever_spoke_the_message_swiped() {
    run(&[
        Case {
            label: "the message swiped is a member's",
            seed: 1,
            ask: Ask {
                chat: &ADA_SPOKE,
                turn: Turn::Swipe,
                ..base(&TALKERS)
            },
            expected: &["ada.png"],
        },
        Case {
            label: "a continue works the same way",
            seed: 1,
            ask: Ask {
                chat: &ADA_SPOKE,
                turn: Turn::Continue,
                ..base(&TALKERS)
            },
            expected: &["ada.png"],
        },
        Case {
            label: "a muted member still answers their own message",
            seed: 1,
            ask: Ask {
                muted: &["ada.png"],
                chat: &ADA_SPOKE,
                turn: Turn::Swipe,
                ..base(&TALKERS)
            },
            expected: &["ada.png"],
        },
        Case {
            label: "the message swiped is the user's",
            seed: 1,
            ask: Ask {
                chat: &ASKED_THEN_ADA,
                turn: Turn::Swipe,
                ..base(&TALKERS)
            },
            expected: &["ada.png"],
        },
        Case {
            label: "the user writes under a member's name, so both answer",
            seed: 1,
            ask: Ask {
                chat: &GRACE_THEN_NAMESAKE,
                turn: Turn::Swipe,
                ..base(&TALKERS)
            },
            expected: &["grace.png", "ada.png"],
        },
        Case {
            label: "the message swiped is narrated",
            seed: 1,
            ask: Ask {
                chat: &ADA_THEN_NARRATED,
                turn: Turn::Swipe,
                ..base(&TALKERS)
            },
            expected: &["ada.png"],
        },
        Case {
            label: "a narration under a member's card asks that member twice",
            seed: 1,
            ask: Ask {
                chat: &ADA_THEN_HER_NARRATION,
                turn: Turn::Swipe,
                ..base(&TALKERS)
            },
            expected: &["ada.png", "ada.png"],
        },
        Case {
            label: "the message swiped is a system note",
            seed: 1,
            ask: Ask {
                chat: &ADA_THEN_NOTED,
                turn: Turn::Swipe,
                ..base(&TALKERS)
            },
            expected: &["ada.png"],
        },
        Case {
            label: "no member has spoken yet",
            seed: 1,
            ask: Ask {
                chat: &ASKED,
                turn: Turn::Swipe,
                ..base(&TALKERS)
            },
            expected: &["ada.png"],
        },
        Case {
            label: "the message swiped is from before group chats",
            seed: 1,
            ask: Ask {
                chat: &UNMARKED,
                turn: Turn::Swipe,
                ..base(&TALKERS)
            },
            expected: &["ada.png"],
        },
        Case {
            label: "the member who spoke is gone",
            seed: 1,
            ask: Ask {
                chat: &DELETED_SPOKE,
                turn: Turn::Swipe,
                ..base(&TALKERS)
            },
            expected: &[],
        },
        Case {
            label: "there is nothing to swipe",
            seed: 1,
            ask: Ask {
                chat: &EMPTY,
                turn: Turn::Swipe,
                ..base(&TALKERS)
            },
            expected: &[],
        },
    ]);
}

/// An impersonation draws one member out of the whole group.
#[test]
fn an_impersonation_draws_any_member_the_muted_included() {
    run(&[
        Case {
            label: "one of the group",
            seed: 1,
            ask: Ask {
                turn: Turn::Impersonate,
                ..base(&TALKERS)
            },
            expected: &["grace.png"],
        },
        Case {
            label: "another seed draws another member",
            seed: 6,
            ask: Ask {
                turn: Turn::Impersonate,
                ..base(&TALKERS)
            },
            expected: &["alan.png"],
        },
        Case {
            label: "a muted group still answers",
            seed: 3,
            ask: Ask {
                muted: &["ada.png", "grace.png", "alan.png"],
                turn: Turn::Impersonate,
                ..base(&TALKERS)
            },
            expected: &["ada.png"],
        },
    ]);
}

/// A quiet turn goes to the member whose message is last, counting system
/// messages, and to the first member where there is none.
#[test]
fn a_quiet_turn_speaks_one_member() {
    run(&[
        Case {
            label: "the member who spoke last",
            seed: 1,
            ask: Ask {
                chat: &GRACE_SPOKE,
                turn: Turn::Quiet,
                ..base(&TALKERS)
            },
            expected: &["grace.png"],
        },
        Case {
            label: "a system note is the last message",
            seed: 1,
            ask: Ask {
                chat: &ADA_THEN_NOTED,
                turn: Turn::Quiet,
                ..base(&TALKERS)
            },
            expected: &["ada.png"],
        },
        Case {
            label: "the chat is empty",
            seed: 1,
            ask: Ask {
                chat: &EMPTY,
                turn: Turn::Quiet,
                ..base(&TALKERS)
            },
            expected: &["ada.png"],
        },
        Case {
            label: "one member at most, though two could answer",
            seed: 1,
            ask: Ask {
                chat: &GRACE_THEN_NAMESAKE,
                turn: Turn::Quiet,
                ..base(&TALKERS)
            },
            expected: &["grace.png"],
        },
        Case {
            label: "no member has spoken yet",
            seed: 1,
            ask: Ask {
                chat: &ASKED,
                turn: Turn::Quiet,
                ..base(&TALKERS)
            },
            expected: &["ada.png"],
        },
        Case {
            label: "the member who spoke is gone",
            seed: 1,
            ask: Ask {
                chat: &DELETED_SPOKE,
                turn: Turn::Quiet,
                ..base(&TALKERS)
            },
            expected: &["ada.png"],
        },
    ]);
}

/// The member the caller forces speaks, muted, swiping or silent though the
/// group may be.
#[test]
fn a_forced_member_speaks_whatever_the_turn_asks() {
    run(&[
        Case {
            label: "a normal turn",
            seed: 1,
            ask: Ask {
                forced: Some("grace.png"),
                ..base(&TALKERS)
            },
            expected: &["grace.png"],
        },
        Case {
            label: "a swipe",
            seed: 1,
            ask: Ask {
                chat: &ADA_SPOKE,
                turn: Turn::Swipe,
                forced: Some("grace.png"),
                ..base(&TALKERS)
            },
            expected: &["grace.png"],
        },
        Case {
            label: "a muted member",
            seed: 1,
            ask: Ask {
                muted: &["grace.png"],
                forced: Some("grace.png"),
                ..base(&TALKERS)
            },
            expected: &["grace.png"],
        },
        Case {
            label: "a manual group while the user writes",
            seed: 1,
            ask: Ask {
                activation: Some(Activation::Manual),
                input: "Hello.",
                forced: Some("grace.png"),
                ..base(&TALKERS)
            },
            expected: &["grace.png"],
        },
    ]);
}
