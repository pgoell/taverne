use serde_json::{Value, json};
use taverne::prompt::world_info::activation::Settings;
use taverne::prompt::world_info::book::{Book, Group};

use crate::{activated, book, chat, named_book, settings, uids};

/// An entry of its own id and order that any chat activates.
fn standing(uid: i64, order: i64) -> Value {
    json!({ "uid": uid, "order": order, "constant": true, "content": "x".repeat(20) })
}

/// The settings with a budget of `cap` tokens. An entry of [`standing`] costs
/// seven tokens, and every entry after it costs seven more.
fn capped(cap: usize) -> Settings {
    Settings {
        budget_cap: cap,
        ..settings()
    }
}

#[test]
fn the_highest_order_is_weighed_first_and_so_lands_last() {
    let books = [book(&[
        standing(1, 300),
        standing(2, 200),
        standing(3, 100),
    ])];

    let out = activated(&books, &chat(&["anything"]), &settings());

    assert_eq!(uids(&out.before), [3, 2, 1]);
}

#[test]
fn entries_of_one_order_keep_the_order_of_the_file() {
    let books = [book(&[standing(5, 100), standing(6, 100)])];

    let out = activated(&books, &chat(&["anything"]), &settings());

    assert_eq!(uids(&out.before), [6, 5]);
}

/// The three selections, each holding one entry, whose orders run the other
/// way round so that a selection cannot be mistaken for an order.
fn selections() -> [Book; 3] {
    [
        named_book("world", Group::Global, &[standing(3, 999)]),
        named_book("chat", Group::Chat, &[standing(1, 1)]),
        named_book("card", Group::Character, &[standing(2, 500)]),
    ]
}

#[test]
fn chat_lore_is_weighed_before_character_lore_and_that_before_global_lore() {
    let out = activated(&selections(), &chat(&["anything"]), &capped(10));

    assert_eq!(uids(&out.before), [1]);
    assert!(out.over_budget);
}

#[test]
fn the_prompt_is_written_by_order_alone_whatever_the_selections_were() {
    let out = activated(&selections(), &chat(&["anything"]), &settings());

    assert_eq!(uids(&out.before), [1, 2, 3]);
}

#[test]
fn a_constant_entry_is_weighed_by_order_like_a_keyword_entry() {
    let books = [book(&[
        json!({ "uid": 1, "order": 999, "key": ["sword"], "content": "x".repeat(20) }),
        standing(2, 1),
    ])];

    let out = activated(&books, &chat(&["a sword here"]), &capped(10));

    assert_eq!(uids(&out.before), [1]);
    assert!(out.over_budget);
}

#[test]
fn an_entry_of_one_book_and_id_is_weighed_once() {
    let books = [
        named_book("world", Group::Chat, &[standing(1, 100)]),
        named_book("world", Group::Global, &[standing(1, 100)]),
    ];

    let out = activated(&books, &chat(&["anything"]), &settings());

    assert_eq!(uids(&out.before), [1]);
}

#[test]
fn the_budget_stops_the_pass_once_an_entry_would_pass_it() {
    let books = [book(&[
        standing(1, 300),
        standing(2, 200),
        standing(3, 100),
    ])];

    let out = activated(&books, &chat(&["anything"]), &capped(20));

    let mut taken = uids(&out.before);
    taken.sort_unstable();
    assert_eq!(taken, [1, 2]);
    assert!(out.over_budget);
}

#[test]
fn a_budget_that_fits_every_entry_leaves_the_pass_whole() {
    let books = [book(&[standing(1, 300), standing(2, 200)])];

    let out = activated(&books, &chat(&["anything"]), &capped(20));

    assert_eq!(uids(&out.before), [2, 1]);
    assert!(!out.over_budget);
}

#[test]
fn the_budget_is_a_share_of_the_context() {
    let books = [book(&[
        standing(1, 400),
        standing(2, 300),
        standing(3, 200),
        standing(4, 100),
    ])];

    let out = activated(
        &books,
        &chat(&["anything"]),
        &Settings {
            max_context: 100,
            budget_percent: 25,
            ..settings()
        },
    );

    let mut taken = uids(&out.before);
    taken.sort_unstable();
    assert_eq!(taken, [1, 2, 3]);
    assert!(out.over_budget);
}

#[test]
fn the_cap_holds_the_budget_down_whatever_the_share_comes_to() {
    let books = [book(&[standing(1, 300), standing(2, 200)])];
    let roomy = Settings {
        max_context: 10_000,
        budget_percent: 100,
        ..settings()
    };

    let out = activated(&books, &chat(&["anything"]), &roomy);
    let capped = activated(
        &books,
        &chat(&["anything"]),
        &Settings {
            budget_cap: 10,
            ..roomy.clone()
        },
    );

    assert_eq!(uids(&out.before), [2, 1]);
    assert_eq!(uids(&capped.before), [1]);
}

#[test]
fn an_entry_that_ignores_the_budget_goes_in_anyway() {
    let ignoring = json!({ "uid": 1, "order": 300, "constant": true, "ignoreBudget": true, "content": "x".repeat(20) });
    let ignores = [book(&[ignoring, standing(2, 200)])];
    let plain = [book(&[standing(1, 300), standing(2, 200)])];

    let out = activated(&ignores, &chat(&["anything"]), &capped(1));
    let without = activated(&plain, &chat(&["anything"]), &capped(1));

    assert_eq!(uids(&out.before), [1]);
    assert!(out.over_budget);
    assert!(without.before.is_empty());
}

#[test]
fn character_strategy_keeps_chat_and_persona_ahead_of_character_and_global() {
    use taverne::prompt::world_info::activation::Strategy;

    let all_scopes = [
        named_book("world", Group::Global, &[standing(4, 999)]),
        named_book("card", Group::Character, &[standing(3, 500)]),
        named_book("persona", Group::Persona, &[standing(2, 10)]),
        named_book("chat", Group::Chat, &[standing(1, 1)]),
    ];
    let without_chat = &all_scopes[..3];
    let char_and_global = &all_scopes[..2];

    for strategy in [
        Strategy::Evenly,
        Strategy::CharacterFirst,
        Strategy::GlobalFirst,
    ] {
        let cap = Settings {
            strategy,
            ..capped(10)
        };
        assert_eq!(
            uids(&activated(&all_scopes, &chat(&["anything"]), &cap).before),
            [1]
        );
        assert_eq!(
            uids(&activated(without_chat, &chat(&["anything"]), &cap).before),
            [2]
        );
    }

    assert_eq!(
        uids(
            &activated(
                char_and_global,
                &chat(&["anything"]),
                &Settings {
                    strategy: Strategy::CharacterFirst,
                    ..capped(10)
                },
            )
            .before
        ),
        [3]
    );
    assert_eq!(
        uids(
            &activated(
                char_and_global,
                &chat(&["anything"]),
                &Settings {
                    strategy: Strategy::GlobalFirst,
                    ..capped(10)
                },
            )
            .before
        ),
        [4]
    );
    assert_eq!(
        uids(
            &activated(
                char_and_global,
                &chat(&["anything"]),
                &Settings {
                    strategy: Strategy::Evenly,
                    ..capped(10)
                },
            )
            .before
        ),
        [4]
    );
}

#[test]
fn include_names_uses_each_messages_actual_speaker_name() {
    use taverne::prompt::macros::context::{Context, Message};

    let books = [book(&[
        json!({ "uid": 1, "key": ["Cid: hello"], "content": "Cid spoke." }),
        json!({ "uid": 2, "key": ["Bob: hello"], "content": "Bob spoke." }),
    ])];
    let context = Context {
        user: "Ada".to_owned(),
        char: "Bob".to_owned(),
        messages: vec![Message {
            name: "Cid".to_owned(),
            text: "hello".to_owned(),
            is_user: false,
            is_system: false,
            ..Message::default()
        }]
        .into(),
        ..Context::default()
    };

    let out = activated(
        &books,
        &context,
        &Settings {
            include_names: true,
            ..settings()
        },
    );

    assert_eq!(uids(&out.before), [1]);
}
