use serde_json::{Value, json};
use taverne::prompt::macros::context::Context;
use taverne::prompt::world_info::activation::Settings;
use taverne::prompt::world_info::book::{Book, Group};

use super::turn;
use crate::{chat, header, named_book, settings, uids};

/// The seed whose first roll is 0.8833: it fails a probability of 80 and
/// lands on the last entry of a group.
const SEED: u64 = 0;

/// A seed whose first roll is 0.1135: it passes a probability of 80 and lands
/// on the first entry of a group.
const OTHER_SEED: u64 = 3;

/// One message is scanned, so a chat that has moved on from the key reaches an
/// entry only through a timer.
fn settings_of_one_message() -> Settings {
    Settings {
        scan_depth: 1,
        ..settings()
    }
}

/// The chat after `turns` turns. Only the oldest message carries the key, so
/// every later turn has to match the entry some other way.
fn after(turns: usize) -> Context {
    let mut messages = vec!["a sword here"];
    messages.extend(vec!["nothing of note"; turns - 1]);
    chat(&messages)
}

/// A book named `world` whose one entry is `raw`, so that a timer is keyed
/// `world.<uid>`.
fn lore(raw: Value) -> [Book; 1] {
    [named_book("world", Group::Global, &[raw])]
}

/// One timer's stored effects, each as its key and the numbers SillyTavern
/// writes beside it.
fn stored(held: &Value, timer: &str) -> Vec<(String, u64, u64, bool)> {
    held["chat_metadata"]["timedWorldInfo"][timer]
        .as_object()
        .expect("the timer holds a map")
        .iter()
        .map(|(key, effect)| {
            assert!(effect["hash"].is_u64(), "the effect names its entry");
            (
                key.clone(),
                effect["start"].as_u64().expect("a start"),
                effect["end"].as_u64().expect("an end"),
                effect["protected"].as_bool().expect("a protected flag"),
            )
        })
        .collect()
}

#[test]
fn three_turns_keep_the_sticky_state_in_the_chat_header() {
    let books = lore(json!({ "uid": 1, "key": ["sword"], "sticky": 2 }));
    let mut held = header();
    let run = |held: &mut Value, turns: usize| {
        turn(
            &books,
            &after(turns),
            &settings_of_one_message(),
            held,
            |_| {},
        )
    };

    let first = run(&mut held, 1);
    let started = stored(&held, "sticky");
    let second = run(&mut held, 2);
    let kept = stored(&held, "sticky");
    let third = run(&mut held, 3);
    let ended = stored(&held, "sticky");

    assert_eq!(uids(&first.before), [1], "the key matched");
    assert_eq!(started, [("world.1".to_owned(), 1, 3, false)]);
    assert_eq!(uids(&second.before), [1], "the sticky held it in");
    assert_eq!(kept, started, "the timer was not restarted");
    assert!(third.before.is_empty(), "the sticky ran out");
    assert!(ended.is_empty());
}

#[test]
fn three_turns_keep_the_cooldown_state_in_the_chat_header() {
    let books = lore(json!({ "uid": 1, "key": ["sword"], "cooldown": 2 }));
    let mut held = header();
    let run = |held: &mut Value, turns: usize| {
        let said = chat(&vec!["a sword here"; turns]);
        turn(&books, &said, &settings_of_one_message(), held, |_| {})
    };

    let first = run(&mut held, 1);
    let started = stored(&held, "cooldown");
    let second = run(&mut held, 2);
    let third = run(&mut held, 3);
    let restarted = stored(&held, "cooldown");

    assert_eq!(uids(&first.before), [1]);
    assert_eq!(started, [("world.1".to_owned(), 1, 3, false)]);
    assert!(second.before.is_empty(), "the cooldown held it out");
    assert_eq!(uids(&third.before), [1], "the cooldown ran out");
    assert_eq!(restarted, [("world.1".to_owned(), 3, 5, false)]);
}

#[test]
fn a_delay_holds_an_entry_back_until_the_chat_is_long_enough_and_is_stored_nowhere() {
    let books = lore(json!({ "uid": 1, "key": ["sword"], "delay": 3 }));
    let mut held = header();
    let run = |held: &mut Value, turns: usize| {
        let said = chat(&vec!["a sword here"; turns]);
        turn(&books, &said, &settings_of_one_message(), held, |_| {})
    };

    let first = run(&mut held, 1);
    let second = run(&mut held, 2);
    let third = run(&mut held, 3);

    assert!(first.before.is_empty());
    assert!(second.before.is_empty());
    assert_eq!(uids(&third.before), [1]);
    let timers = held["chat_metadata"]["timedWorldInfo"]
        .as_object()
        .expect("the timers are a map");
    assert_eq!(timers.keys().collect::<Vec<_>>(), ["sticky", "cooldown"]);
}

#[test]
fn an_ended_sticky_puts_its_entry_on_a_protected_cooldown() {
    let books = lore(json!({ "uid": 1, "key": ["sword"], "sticky": 1, "cooldown": 2 }));
    let mut held = header();
    let run = |held: &mut Value, turns: usize| {
        turn(
            &books,
            &after(turns),
            &settings_of_one_message(),
            held,
            |_| {},
        )
    };

    run(&mut held, 1);
    assert_eq!(
        stored(&held, "cooldown"),
        [("world.1".to_owned(), 1, 3, false)]
    );

    let second = run(&mut held, 2);

    assert!(second.before.is_empty(), "the cooldown took over");
    assert!(stored(&held, "sticky").is_empty());
    assert_eq!(
        stored(&held, "cooldown"),
        [("world.1".to_owned(), 2, 4, true)]
    );
}

#[test]
fn a_sticky_entry_does_not_roll_its_probability_again() {
    let books = lore(json!({ "uid": 1, "key": ["sword"], "sticky": 2, "probability": 80 }));
    let mut held = header();

    let first = turn(
        &books,
        &after(1),
        &settings_of_one_message(),
        &mut held,
        |scan| scan.seed = OTHER_SEED,
    );
    let second = turn(
        &books,
        &after(2),
        &settings_of_one_message(),
        &mut held,
        |scan| scan.seed = SEED,
    );

    assert_eq!(uids(&first.before), [1], "the first roll passed");
    assert_eq!(uids(&second.before), [1], "the sticky needed no roll");
}

#[test]
fn a_sticky_entry_wins_its_inclusion_group_without_a_roll() {
    let member = |uid: i64, order: i64, sticky: i64| json!({ "uid": uid, "order": order, "key": ["sword"], "group": "weapons", "sticky": sticky });
    let books = [named_book(
        "world",
        Group::Global,
        &[member(1, 200, 2), member(2, 100, 0)],
    )];
    let mut held = header();
    let said = chat(&["a sword here", "a sword here"]);

    let first = turn(
        &books,
        &after(1),
        &settings_of_one_message(),
        &mut held,
        |scan| {
            scan.seed = OTHER_SEED;
        },
    );
    let second = turn(
        &books,
        &said,
        &settings_of_one_message(),
        &mut held,
        |scan| {
            scan.seed = SEED;
        },
    );

    assert_eq!(uids(&first.before), [1], "the first roll won it the group");
    assert_eq!(uids(&second.before), [1], "the sticky held the group");
}

#[test]
fn a_hand_written_timer_that_is_not_an_object_is_dropped() {
    let books = lore(json!({ "uid": 1, "key": ["sword"], "sticky": 2 }));
    let mut held = json!({ "chat_metadata": { "timedWorldInfo": {
        "sticky": { "world.1": "nonsense" },
        "cooldown": 7,
    } } });

    let out = turn(
        &books,
        &after(1),
        &settings_of_one_message(),
        &mut held,
        |_| {},
    );

    assert_eq!(uids(&out.before), [1]);
    assert_eq!(
        stored(&held, "sticky"),
        [("world.1".to_owned(), 1, 3, false)]
    );
    assert!(stored(&held, "cooldown").is_empty());
}
