use serde_json::json;
use taverne::prompt::world_info::activation::Settings;

use super::rolled;
use crate::{book, chat, checked, settings, uids};

/// The seed whose first roll is 88.33, so that a probability of 90 passes and
/// one of 80 does not.
const SEED: u64 = 0;

/// A seed whose first roll is 11.35, which the same probabilities answer the
/// other way round.
const OTHER_SEED: u64 = 3;

#[test]
fn a_probability_is_weighed_against_one_roll() {
    checked(
        &settings(),
        &[
            (
                "a probability of 100 needs no roll",
                json!({ "constant": true, "probability": 100 }),
                &["anything"],
                true,
            ),
            (
                "a roll under the probability lets the entry in",
                json!({ "constant": true, "probability": 90 }),
                &["anything"],
                true,
            ),
            (
                "a roll over the probability keeps the entry out",
                json!({ "constant": true, "probability": 80 }),
                &["anything"],
                false,
            ),
            (
                "the probability is the highest roll that still passes",
                json!({ "constant": true, "probability": 89 }),
                &["anything"],
                true,
            ),
            (
                "a probability the roll just passes keeps the entry out",
                json!({ "constant": true, "probability": 88 }),
                &["anything"],
                false,
            ),
            (
                "an entry that does not use probability never rolls",
                json!({ "constant": true, "probability": 1, "useProbability": false }),
                &["anything"],
                true,
            ),
            (
                "a probability of zero never lets the entry in",
                json!({ "constant": true, "probability": 0 }),
                &["anything"],
                false,
            ),
            (
                "a keyword entry rolls once its keys have matched",
                json!({ "key": ["sword"], "probability": 80 }),
                &["a sword here"],
                false,
            ),
            (
                "a keyword entry whose keys matched and whose roll passed goes in",
                json!({ "key": ["sword"], "probability": 90 }),
                &["a sword here"],
                true,
            ),
        ],
        |books, chat, settings| rolled(books, chat, settings, SEED),
    );
}

#[test]
fn the_seed_decides_the_roll_and_nothing_else_does() {
    let books = [book(&[json!({ "constant": true, "probability": 50 })])];
    let said = chat(&["anything"]);

    let unlucky = rolled(&books, &said, &settings(), SEED);
    let again = rolled(&books, &said, &settings(), SEED);
    let lucky = rolled(&books, &said, &settings(), OTHER_SEED);

    assert!(unlucky.before.is_empty());
    assert_eq!(again, unlucky);
    assert_eq!(uids(&lucky.before), [0]);
}

#[test]
fn each_entry_takes_the_next_roll_in_turn() {
    let rolling = |uid: i64, order: i64| json!({ "uid": uid, "order": order, "constant": true, "probability": 50 });
    let books = [book(&[rolling(1, 300), rolling(2, 200), rolling(3, 100)])];

    let out = rolled(&books, &chat(&["anything"]), &settings(), SEED);

    assert_eq!(uids(&out.before), [3, 2]);
}

#[test]
fn an_entry_that_failed_its_roll_does_not_roll_again_in_a_later_pass() {
    let recursive = Settings {
        recursive: true,
        ..settings()
    };
    let books = [book(&[
        json!({ "uid": 1, "order": 300, "constant": true, "content": "sharp" }),
        json!({ "uid": 2, "order": 200, "key": ["sword"], "probability": 80, "content": "rust" }),
    ])];

    let out = rolled(&books, &chat(&["a sword here"]), &recursive, SEED);

    assert_eq!(uids(&out.before), [1]);
}
