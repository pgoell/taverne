use serde_json::{Value, json};
use taverne::prompt::world_info::activation::Settings;

use super::with;
use crate::{book, chat, settings, uids};

/// The settings with recursion on, which is what makes the content of an
/// activated entry a haystack for the next pass.
fn recursive() -> Settings {
    Settings {
        recursive: true,
        ..settings()
    }
}

/// A chat whose messages match none of the keys below, so that only recursion
/// can reach them.
const QUIET: [&str; 1] = ["nothing of note"];

fn plain(books: &[Value], settings: &Settings) -> Vec<i64> {
    let out = with(&[book(books)], &chat(&QUIET), settings, |_| {});
    uids(&out.before)
}

#[test]
fn an_activated_entrys_content_activates_another_only_under_recursion() {
    let books = [
        json!({ "uid": 1, "order": 200, "constant": true, "content": "a sword lies here" }),
        json!({ "uid": 2, "order": 100, "key": ["sword"], "content": "it is sharp" }),
    ];

    assert_eq!(plain(&books, &settings()), [1]);
    assert_eq!(plain(&books, &recursive()), [2, 1]);
}

#[test]
fn prevent_recursion_keeps_an_entrys_content_out_of_the_next_pass() {
    let books = [
        json!({ "uid": 1, "order": 200, "constant": true, "preventRecursion": true, "content": "a sword lies here" }),
        json!({ "uid": 2, "order": 100, "key": ["sword"] }),
    ];

    assert_eq!(plain(&books, &recursive()), [1]);
}

#[test]
fn exclude_recursion_keeps_an_entry_out_of_a_recursion_pass_alone() {
    let books = [
        json!({ "uid": 1, "order": 200, "constant": true, "content": "a sword lies here" }),
        json!({ "uid": 2, "order": 100, "key": ["sword"], "excludeRecursion": true }),
    ];

    assert_eq!(plain(&books, &recursive()), [1]);

    let out = with(
        &[book(&books)],
        &chat(&["a sword here"]),
        &recursive(),
        |_| {},
    );

    assert_eq!(uids(&out.before), [2, 1]);
}

#[test]
fn delay_until_recursion_holds_an_entry_back_until_a_recursion_pass() {
    let books = [
        json!({ "uid": 1, "order": 200, "constant": true, "content": "a sword lies here" }),
        json!({ "uid": 2, "order": 100, "key": ["sword"], "delayUntilRecursion": true }),
    ];
    let said = chat(&["a sword here"]);

    let out = with(&[book(&books)], &said, &recursive(), |_| {});
    let without = with(&[book(&books)], &said, &settings(), |_| {});

    assert_eq!(uids(&out.before), [2, 1]);
    assert_eq!(uids(&without.before), [1]);
}

#[test]
fn a_second_delay_level_opens_a_recursion_pass_of_its_own() {
    let books = [
        json!({ "uid": 1, "order": 200, "key": ["sword"], "delayUntilRecursion": 1 }),
        json!({ "uid": 2, "order": 100, "key": ["sword"], "delayUntilRecursion": 2 }),
    ];

    let out = with(
        &[book(&books)],
        &chat(&["a sword here"]),
        &settings(),
        |_| {},
    );

    assert_eq!(uids(&out.before), [2, 1]);
}

#[test]
fn the_delay_until_recursion_levels_open_one_pass_at_a_time() {
    let books = [
        json!({ "uid": 1, "order": 300, "constant": true, "content": "one" }),
        json!({ "uid": 2, "order": 200, "key": ["one"], "delayUntilRecursion": 1, "content": "two" }),
        json!({ "uid": 3, "order": 100, "key": ["two"], "delayUntilRecursion": 2, "content": "three" }),
    ];

    assert_eq!(plain(&books, &recursive()), [3, 2, 1]);
}

#[test]
fn max_recursion_steps_caps_how_many_passes_the_scan_makes() {
    let books = [
        json!({ "uid": 1, "order": 300, "constant": true, "content": "one" }),
        json!({ "uid": 2, "order": 200, "key": ["one"], "content": "two" }),
        json!({ "uid": 3, "order": 100, "key": ["two"] }),
    ];
    let capped = |steps: usize| Settings {
        max_recursion_steps: steps,
        ..recursive()
    };

    assert_eq!(plain(&books, &capped(1)), [1]);
    assert_eq!(plain(&books, &capped(2)), [2, 1]);
    assert_eq!(plain(&books, &capped(0)), [3, 2, 1]);
}

/// The entries of a four message chat, one per depth, so that widening the
/// scan reaches one more of them each pass.
fn by_depth() -> [Value; 3] {
    [
        json!({ "uid": 1, "order": 300, "key": ["four"] }),
        json!({ "uid": 2, "order": 200, "key": ["two"] }),
        json!({ "uid": 3, "order": 100, "key": ["one"] }),
    ]
}

#[test]
fn min_activations_widens_the_scan_depth_until_enough_entries_are_in() {
    let books = [book(&by_depth())];
    let said = chat(&["one", "two", "three", "four"]);
    let least = |wanted: usize| Settings {
        min_activations: wanted,
        ..settings()
    };

    let none = with(&books, &said, &least(0), |_| {});
    let two = with(&books, &said, &least(2), |_| {});
    let four = with(&books, &said, &least(4), |_| {});

    assert_eq!(uids(&none.before), [1]);
    assert_eq!(uids(&two.before), [2, 1]);
    assert_eq!(uids(&four.before), [3, 2, 1]);
}

#[test]
fn min_activations_stops_at_the_depth_it_may_not_pass() {
    let books = [book(&by_depth())];
    let said = chat(&["one", "two", "three", "four"]);
    let capped = Settings {
        min_activations: 4,
        min_activations_depth_max: 2,
        ..settings()
    };

    let out = with(&books, &said, &capped, |_| {});

    assert_eq!(uids(&out.before), [2, 1]);
}

#[test]
fn a_min_activations_pass_follows_the_recursion_passes() {
    let books = [book(&[
        json!({ "uid": 1, "order": 300, "key": ["three"], "content": "a sword lies here" }),
        json!({ "uid": 2, "order": 200, "key": ["two"] }),
        json!({ "uid": 3, "order": 100, "key": ["sword"] }),
    ])];
    let deepening = Settings {
        scan_depth: 1,
        min_activations: 3,
        ..recursive()
    };

    let out = with(&books, &chat(&["one", "two", "three"]), &deepening, |_| {});

    assert_eq!(uids(&out.before), [3, 2, 1]);
}

#[test]
fn an_inclusion_group_that_already_has_an_entry_in_the_prompt_takes_no_second() {
    let grouped = [
        json!({ "uid": 1, "order": 300, "constant": true, "group": "weapons", "content": "a sword lies here" }),
        json!({ "uid": 2, "order": 100, "key": ["sword"], "group": "weapons" }),
    ];
    let ungrouped = [
        json!({ "uid": 1, "order": 300, "constant": true, "content": "a sword lies here" }),
        json!({ "uid": 2, "order": 100, "key": ["sword"], "group": "weapons" }),
    ];

    assert_eq!(plain(&grouped, &recursive()), [1]);
    assert_eq!(plain(&ungrouped, &recursive()), [2, 1]);
}

#[test]
fn an_over_budget_entry_does_not_feed_recursion() {
    let books = [
        json!({ "uid": 1, "order": 300, "constant": true, "content": "x".repeat(40) }),
        json!({ "uid": 2, "order": 200, "constant": true, "content": "secret_trigger_word ".repeat(8) }),
        json!({ "uid": 3, "order": 100, "key": ["secret_trigger_word"], "ignoreBudget": true, "delayUntilRecursion": 1, "content": "chained" }),
    ];
    let tight = Settings {
        budget_cap: 15,
        ..recursive()
    };

    assert_eq!(plain(&books, &tight), [1]);
}

#[test]
fn prevent_recursion_entries_still_count_against_later_pass_budget() {
    let books = [
        json!({ "uid": 1, "order": 300, "constant": true, "preventRecursion": true, "content": "x".repeat(20) }),
        json!({ "uid": 2, "order": 200, "constant": true, "content": "trigger" }),
        json!({ "uid": 3, "order": 100, "key": ["trigger"], "content": "y".repeat(20) }),
    ];
    let tight = Settings {
        budget_cap: 15,
        ..recursive()
    };

    let mut taken = plain(&books, &tight);
    taken.sort_unstable();
    assert_eq!(taken, [1, 2]);
}
