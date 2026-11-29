use serde_json::{Value, json};
use taverne::prompt::world_info::activation::Settings;

use super::rolled;
use crate::{book, chat, settings, uids};

/// The seed whose first roll is 0.8833, which lands in the last share of a
/// group's weight.
const SEED: u64 = 0;

/// A seed whose first roll is 0.1135, which lands in the first share.
const OTHER_SEED: u64 = 3;

/// A constant entry of the inclusion group `weapons`.
fn member(uid: i64, order: i64) -> Value {
    json!({ "uid": uid, "order": order, "constant": true, "group": "weapons" })
}

#[test]
fn a_roll_lets_one_entry_of_an_inclusion_group_in() {
    let books = [book(&[member(1, 200), member(2, 100)])];
    let said = chat(&["anything"]);

    let late = rolled(&books, &said, &settings(), SEED);
    let early = rolled(&books, &said, &settings(), OTHER_SEED);

    assert_eq!(uids(&late.before), [2]);
    assert_eq!(uids(&early.before), [1]);
}

#[test]
fn a_group_weight_pulls_the_roll_towards_its_entry() {
    let weighted = |uid: i64, order: i64, weight: i64| json!({ "uid": uid, "order": order, "constant": true, "group": "weapons", "groupWeight": weight });
    let heavy_first = [book(&[weighted(1, 200, 900), weighted(2, 100, 100)])];
    let heavy_last = [book(&[weighted(1, 200, 100), weighted(2, 100, 900)])];
    let said = chat(&["anything"]);

    let first = rolled(&heavy_first, &said, &settings(), SEED);
    let last = rolled(&heavy_last, &said, &settings(), SEED);

    assert_eq!(uids(&first.before), [1]);
    assert_eq!(uids(&last.before), [2]);
}

#[test]
fn a_group_override_wins_the_group_without_a_roll() {
    let overriding = json!({ "uid": 2, "order": 200, "constant": true, "group": "weapons", "groupOverride": true });
    let books = [book(&[overriding, member(1, 100)])];

    let out = rolled(&books, &chat(&["anything"]), &settings(), SEED);

    assert_eq!(uids(&out.before), [2]);
}

#[test]
fn the_highest_order_wins_among_the_entries_that_override_the_group() {
    let overriding = |uid: i64, order: i64| json!({ "uid": uid, "order": order, "constant": true, "group": "weapons", "groupOverride": true });
    let books = [book(&[
        overriding(1, 300),
        overriding(2, 200),
        member(3, 100),
    ])];

    let out = rolled(&books, &chat(&["anything"]), &settings(), SEED);

    assert_eq!(uids(&out.before), [1]);
}

#[test]
fn a_group_of_one_entry_lets_it_in_with_no_roll() {
    let books = [book(&[
        member(1, 100),
        json!({ "uid": 2, "constant": true }),
    ])];

    let out = rolled(&books, &chat(&["anything"]), &settings(), SEED);

    assert_eq!(uids(&out.before), [2, 1]);
}

#[test]
fn an_entry_of_several_groups_is_weighed_in_each_of_them() {
    let books = [book(&[
        json!({ "uid": 1, "order": 200, "constant": true, "group": "weapons, armour" }),
        json!({ "uid": 2, "order": 100, "constant": true, "group": "armour" }),
    ])];
    let said = chat(&["anything"]);

    let late = rolled(&books, &said, &settings(), SEED);
    let early = rolled(&books, &said, &settings(), OTHER_SEED);

    assert_eq!(uids(&late.before), [2]);
    assert_eq!(uids(&early.before), [1]);
}

#[test]
fn group_scoring_lets_in_the_entry_that_matches_the_most_keys() {
    let books = [book(&[
        json!({ "uid": 1, "order": 200, "key": ["sword"], "group": "weapons" }),
        json!({ "uid": 2, "order": 100, "key": ["sword", "blade"], "group": "weapons" }),
    ])];
    let scoring = Settings {
        use_group_scoring: true,
        ..settings()
    };

    let out = rolled(&books, &chat(&["a sword and a blade"]), &scoring, SEED);

    assert_eq!(uids(&out.before), [2]);
}

#[test]
fn an_entry_can_ask_for_group_scoring_where_the_settings_leave_it_off() {
    let books = [book(&[
        json!({ "uid": 1, "order": 200, "key": ["sword", "blade"], "group": "weapons" }),
        json!({ "uid": 2, "order": 100, "key": ["sword"], "group": "weapons", "useGroupScoring": true }),
    ])];
    let said = chat(&["a sword and a blade"]);

    let scored = rolled(&books, &said, &settings(), SEED);
    let unscored = {
        let plain = [book(&[
            json!({ "uid": 1, "order": 200, "key": ["sword", "blade"], "group": "weapons" }),
            json!({ "uid": 2, "order": 100, "key": ["sword"], "group": "weapons" }),
        ])];
        rolled(&plain, &said, &settings(), SEED)
    };

    assert_eq!(uids(&scored.before), [1]);
    assert_eq!(uids(&unscored.before), [2]);
}

#[test]
fn a_matched_secondary_key_raises_the_group_score_only_under_and_any() {
    let books = [book(&[
        json!({ "uid": 1, "order": 200, "key": ["sword"], "keysecondary": ["rust"], "selectiveLogic": 0, "group": "weapons" }),
        json!({ "uid": 2, "order": 100, "key": ["sword"], "keysecondary": ["shield"], "selectiveLogic": 2, "group": "weapons" }),
    ])];
    let scoring = Settings {
        use_group_scoring: true,
        ..settings()
    };

    let out = rolled(&books, &chat(&["a rusty sword"]), &scoring, SEED);

    assert_eq!(uids(&out.before), [1]);
}
