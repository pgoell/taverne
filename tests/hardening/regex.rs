use serde_json::json;
use taverne::prompt::macros::context::Context;
use taverne::prompt::macros::context::variables::Variables;
use taverne::prompt::regex::pattern::Pattern;
use taverne::prompt::regex::script::{Placement, Script};
use taverne::prompt::regex::scripts::{At, MAX_OUTPUT_BYTES, Scripts, Stage};

use crate::{Dice, soon};

const PIECES: &[&str] = &[
    "a", "b", ".", "é", "😀", "(", ")", "(?:", "(?=", "(?!", "(?<=", "(?<!", "(?<n>", "(?<",
    "(?i:", "(?", "[", "]", "[^", "{", "}", "{2}", "{1,", "{1,3}", "{99999}", "*", "+", "?", "+?",
    "|", "^", "$", "\\", "\\1", "\\9", "\\k<n>", "\\k", "\\u{", "\\uD83D", "\\x4", "\\p{L}", "\\b",
    "\\B", "\\w", "\\S", "\\c", "-", ",", ">", "/",
];

const REPLACEMENTS: &[&str] = &[
    "x",
    "$",
    "$$",
    "$0",
    "$1",
    "$2",
    "$3",
    "$99999999999999999999",
    "$<n>",
    "$<",
    "{{match}}",
    "{{",
    "}}",
    "é",
];

fn applied(find: &str, replace: &str, text: &str) -> String {
    let scripts = Scripts::new(vec![Script::from_value(&json!({
        "findRegex": find,
        "replaceString": replace,
        "placement": [2],
    }))]);
    let at = At {
        placement: Placement::AiOutput,
        stage: Stage::Stored,
        depth: None,
        edit: false,
        character: None,
    };
    scripts.apply(text, &at, &Context::default(), &mut Variables::default())
}

#[test]
fn malformed_patterns_and_replacements_end_within_their_limits() {
    let mut compiled = 0;
    for seed in 0..1_500 {
        let mut dice = Dice::new(seed);
        let body = dice.text(PIECES, 12);
        let flags = dice.of(&["", "g", "gi", "gu", "gs", "gg", "x"]);
        let source = format!("/{body}/{flags}");
        let replace = dice.text(REPLACEMENTS, 6);
        let text = dice.text(&["a", "b", "ab", "é", "😀", "\n", "/"], 24);

        soon(&format!("seed {seed}, {source:?}"), || {
            if let Some(pattern) = Pattern::parse(&source) {
                compiled += 1;
                let hit = pattern.test(&text);
                if let Some(groups) = pattern.groups_in(&text) {
                    assert_eq!(hit, !groups.is_empty(), "seed {seed}, {source:?}");
                }
                if let Some(replaced) = pattern.replace_in(&text, &replace) {
                    assert!(hit || replaced == text, "seed {seed}, {source:?}");
                }
            }
            applied(&source, &replace, &text);
        });
    }
    assert!(compiled > 300, "only {compiled} patterns were any good");
}

#[test]
fn long_malformed_patterns_are_read_in_time() {
    for seed in 0..60 {
        let mut dice = Dice::new(seed);
        let unit = dice.text(PIECES, 3);
        let source = unit.repeat(40_000 / unit.len().max(1));

        soon(&format!("seed {seed}, {unit:?} repeated"), || {
            drop(Pattern::parse(&source));
        });
    }
}

/// A literal pattern's answer has a length that is known beforehand, so the
/// limit can be tried from both of its sides.
#[test]
fn a_replacement_is_kept_exactly_up_to_the_output_limit() {
    for seed in 0..24 {
        let mut dice = Dice::new(seed);
        let matches = 1 + dice.below(40);
        let replace = "x".repeat(dice.below(MAX_OUTPUT_BYTES / matches / 2));
        let wanted = MAX_OUTPUT_BYTES + dice.below(5) - 2;
        let around = wanted - matches * replace.len();
        let before = dice.below(around);
        let text = format!(
            "{}{}{}",
            "b".repeat(before),
            "a".repeat(matches),
            "b".repeat(around - before)
        );

        let replaced = soon(&format!("seed {seed}"), || {
            Pattern::parse("/a/g").unwrap().replace_in(&text, &replace)
        });
        let kept = applied("/a/g", &replace, &text);

        if wanted <= MAX_OUTPUT_BYTES {
            let replaced = replaced.expect("it fits");
            assert!(replaced == text.replace('a', &replace), "seed {seed}");
            assert!(kept == replaced, "seed {seed}");
        } else {
            assert!(replaced.is_none(), "seed {seed}");
            assert!(kept == text, "seed {seed}");
        }
    }
}
