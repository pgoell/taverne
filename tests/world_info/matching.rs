use serde_json::json;
use taverne::prompt::macros::context::{Context, Message};
use taverne::prompt::world_info::activation::Settings;

use crate::{activated, book, chat, check, settings};

#[test]
fn a_key_is_looked_for_in_the_newest_messages() {
    check(
        &settings(),
        &[
            (
                "a key in the message activates the entry",
                json!({ "key": ["sword"] }),
                &["a sword here"],
                true,
            ),
            (
                "a key the message lacks does not",
                json!({ "key": ["shield"] }),
                &["a sword here"],
                false,
            ),
            (
                "one of several keys is enough",
                json!({ "key": ["shield", "sword"] }),
                &["a sword here"],
                true,
            ),
            (
                "an entry without a key never activates",
                json!({ "content": "a sword" }),
                &["a sword here"],
                false,
            ),
            (
                "a constant entry activates without a key",
                json!({ "constant": true }),
                &["nothing of note"],
                true,
            ),
            (
                "a key is trimmed before it is looked for",
                json!({ "key": ["  sword  "] }),
                &["a sword here"],
                true,
            ),
            (
                "a key that is all space is skipped",
                json!({ "key": ["   "] }),
                &["a sword here"],
                false,
            ),
            (
                "a macro in a key resolves to the persona",
                json!({ "key": ["{{user}}"] }),
                &["hello Ada"],
                true,
            ),
            (
                "a macro in a key resolves to the character",
                json!({ "key": ["{{char}}"] }),
                &["hello Bob"],
                true,
            ),
            (
                "a disabled entry stays out",
                json!({ "key": ["sword"], "disable": true }),
                &["a sword here"],
                false,
            ),
        ],
    );
}

#[test]
fn case_and_whole_words_decide_what_counts_as_a_match() {
    check(
        &settings(),
        &[
            (
                "case is ignored by default",
                json!({ "key": ["SwOrD"] }),
                &["a sword here"],
                true,
            ),
            (
                "an entry can ask for case",
                json!({ "key": ["Sword"], "caseSensitive": true }),
                &["a sword here"],
                false,
            ),
            (
                "an entry asking for case matches its own case",
                json!({ "key": ["Sword"], "caseSensitive": true }),
                &["a Sword here"],
                true,
            ),
            (
                "case folds past ascii",
                json!({ "key": ["CAFÉ"] }),
                &["a café here"],
                true,
            ),
            (
                "a key inside a word matches by default",
                json!({ "key": ["cat"] }),
                &["concatenate"],
                true,
            ),
            (
                "whole words leave a key inside a word out",
                json!({ "key": ["cat"], "matchWholeWords": true }),
                &["concatenate"],
                false,
            ),
            (
                "whole words take punctuation as a boundary",
                json!({ "key": ["cat"], "matchWholeWords": true }),
                &["the cat."],
                true,
            ),
            (
                "whole words fold case too",
                json!({ "key": ["CAT"], "matchWholeWords": true }),
                &["the cat."],
                true,
            ),
            (
                "whole words take a key of several words as a substring",
                json!({ "key": ["big cat"], "matchWholeWords": true }),
                &["a big cathedral"],
                true,
            ),
            (
                "a letter past ascii counts as a boundary",
                json!({ "key": ["caf"], "matchWholeWords": true }),
                &["a café here"],
                true,
            ),
        ],
    );
}

#[test]
fn an_entry_falls_back_to_the_global_matching_settings() {
    check(
        &Settings {
            case_sensitive: true,
            match_whole_words: true,
            ..settings()
        },
        &[
            (
                "the global case setting holds",
                json!({ "key": ["Sword"] }),
                &["a sword here"],
                false,
            ),
            (
                "an entry turns the global case setting off",
                json!({ "key": ["Sword"], "caseSensitive": false }),
                &["a sword here"],
                true,
            ),
            (
                "the global whole-word setting holds",
                json!({ "key": ["cat"] }),
                &["concatenate"],
                false,
            ),
            (
                "an entry turns the global whole-word setting off",
                json!({ "key": ["cat"], "matchWholeWords": false }),
                &["concatenate"],
                true,
            ),
        ],
    );
}

#[test]
fn a_key_written_as_a_pattern_is_a_regular_expression() {
    check(
        &settings(),
        &[
            (
                "a pattern matches what it describes",
                json!({ "key": ["/sw[o]rd/"] }),
                &["a sword here"],
                true,
            ),
            (
                "a pattern that describes nothing in the chat does not match",
                json!({ "key": ["/sh[i]eld/"] }),
                &["a sword here"],
                false,
            ),
            (
                "the i flag ignores case",
                json!({ "key": ["/SWORD/i"] }),
                &["a sword here"],
                true,
            ),
            (
                "a pattern overrides the case setting",
                json!({ "key": ["/sword/"], "caseSensitive": true }),
                &["a SWORD here"],
                false,
            ),
            (
                "a pattern overrides whole words",
                json!({ "key": ["/cat/"], "matchWholeWords": true }),
                &["concatenate"],
                true,
            ),
            (
                "a pattern that does not compile is plain text",
                json!({ "key": ["/[unclosed/"] }),
                &["a /[unclosed/ here"],
                true,
            ),
            (
                "an unescaped slash leaves the key plain text",
                json!({ "key": ["/a/b/"] }),
                &["x/a/b/y"],
                true,
            ),
            (
                "an escaped slash stays part of the pattern",
                json!({ "key": ["/a\\/b/"] }),
                &["x a/b y"],
                true,
            ),
            (
                "an empty pattern is plain text",
                json!({ "key": ["//"] }),
                &["a // here"],
                true,
            ),
            (
                "a flag the pattern cannot carry leaves the key plain text",
                json!({ "key": ["/sword/z"] }),
                &["a /sword/z here"],
                true,
            ),
        ],
    );
}

#[test]
fn the_secondary_keys_decide_by_their_logic() {
    let selective = |logic: i64| json!({ "key": ["ash"], "keysecondary": ["birch", "cedar"], "selective": true, "selectiveLogic": logic });
    check(
        &settings(),
        &[
            (
                "and any needs one secondary key",
                selective(0),
                &["ash alone"],
                false,
            ),
            (
                "and any takes one secondary key",
                selective(0),
                &["ash and birch"],
                true,
            ),
            (
                "not all needs one secondary key missing",
                selective(1),
                &["ash and birch"],
                true,
            ),
            (
                "not all turns down every secondary key present",
                selective(1),
                &["ash, birch and cedar"],
                false,
            ),
            (
                "not any takes no secondary key at all",
                selective(2),
                &["ash alone"],
                true,
            ),
            (
                "not any turns down one secondary key",
                selective(2),
                &["ash and birch"],
                false,
            ),
            (
                "and all needs every secondary key",
                selective(3),
                &["ash and birch"],
                false,
            ),
            (
                "and all takes every secondary key",
                selective(3),
                &["ash, birch and cedar"],
                true,
            ),
            (
                "an entry that is not selective ignores its secondary keys",
                json!({ "key": ["ash"], "keysecondary": ["birch"], "selective": false }),
                &["ash alone"],
                true,
            ),
            (
                "no secondary key leaves the primary key alone",
                json!({ "key": ["ash"], "keysecondary": [], "selective": true }),
                &["ash alone"],
                true,
            ),
            (
                "a secondary key that resolves to nothing counts as missing",
                json!({ "key": ["ash"], "keysecondary": ["   "], "selectiveLogic": 1 }),
                &["ash alone"],
                true,
            ),
            (
                "a secondary key that resolves to nothing never matches",
                json!({ "key": ["ash"], "keysecondary": ["   "], "selectiveLogic": 0 }),
                &["ash alone"],
                false,
            ),
            (
                "the secondary keys are weighed for each primary key that matches",
                json!({ "key": ["elm", "ash"], "keysecondary": ["birch"], "selectiveLogic": 0 }),
                &["ash and birch"],
                true,
            ),
        ],
    );
}

#[test]
fn the_scan_depth_decides_how_far_back_a_key_is_looked_for() {
    check(
        &settings(),
        &[
            (
                "the default depth reaches the newest two messages",
                json!({ "key": ["two"] }),
                &["one", "two", "three"],
                true,
            ),
            (
                "the default depth stops before the third newest",
                json!({ "key": ["one"] }),
                &["one", "two", "three"],
                false,
            ),
            (
                "an entry can scan deeper",
                json!({ "key": ["one"], "scanDepth": 3 }),
                &["one", "two", "three"],
                true,
            ),
            (
                "an entry can scan less deep",
                json!({ "key": ["two"], "scanDepth": 1 }),
                &["one", "two", "three"],
                false,
            ),
            (
                "an entry of depth zero scans nothing",
                json!({ "key": ["three"], "scanDepth": 0 }),
                &["one", "two", "three"],
                false,
            ),
            (
                "a constant entry activates at depth zero",
                json!({ "constant": true, "scanDepth": 0 }),
                &["one", "two", "three"],
                true,
            ),
            (
                "a depth past the chat scans all of it",
                json!({ "key": ["one"], "scanDepth": 99 }),
                &["one", "two", "three"],
                true,
            ),
            (
                "a negative depth falls back to the global setting",
                json!({ "key": ["two"], "scanDepth": -1 }),
                &["one", "two", "three"],
                true,
            ),
            (
                "an empty chat leaves every key unmatched",
                json!({ "key": ["one"] }),
                &[],
                false,
            ),
        ],
    );
}

#[test]
fn a_global_depth_of_zero_leaves_only_the_constant_entries() {
    check(
        &Settings {
            scan_depth: 0,
            ..settings()
        },
        &[
            (
                "a keyword entry stays out",
                json!({ "key": ["three"] }),
                &["one", "two", "three"],
                false,
            ),
            (
                "a constant entry goes in",
                json!({ "constant": true }),
                &["one", "two", "three"],
                true,
            ),
            (
                "an entry of its own depth still scans",
                json!({ "key": ["three"], "scanDepth": 1 }),
                &["one", "two", "three"],
                true,
            ),
        ],
    );
}

#[test]
fn the_speakers_names_are_scanned_with_their_messages() {
    let entry = json!({ "key": ["Bob"] });
    let books = [book(&[entry])];
    let said = chat(&["hello there"]);

    let with_names = activated(&books, &said, &Settings::default());
    let without = activated(&books, &said, &settings());

    assert_eq!(with_names.before.len(), 1);
    assert!(without.before.is_empty());
}

#[test]
fn the_persona_is_named_on_its_own_messages() {
    let books = [book(&[json!({ "key": ["Ada"] })])];
    let said = Context {
        messages: vec![Message {
            text: "hello there".to_owned(),
            is_user: true,
            ..Message::default()
        }]
        .into(),
        ..chat(&[])
    };

    assert_eq!(
        activated(&books, &said, &Settings::default()).before.len(),
        1
    );
}

#[test]
fn a_system_note_is_not_scanned() {
    let books = [book(&[json!({ "key": ["sword"] })])];
    let said = Context {
        messages: vec![Message {
            text: "a sword here".to_owned(),
            is_system: true,
            ..Message::default()
        }]
        .into(),
        ..chat(&[])
    };

    assert!(activated(&books, &said, &settings()).before.is_empty());
}
