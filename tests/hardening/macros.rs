use serde_json::{Map, json};
use taverne::prompt::macros::context::Context;
use taverne::prompt::macros::context::variables::Variables;
use taverne::prompt::macros::engine::{MAX_OUTPUT_BYTES, evaluate};

use crate::{Dice, soon};

const PIECES: &[&str] = &[
    "{{",
    "}}",
    "::",
    "{{if ",
    "{{else}}",
    "{{/if}}",
    "{{getvar::big}}",
    "{{setvar::a::",
    "{{getvar::a}}",
    "{{incvar::n}}",
    "{{original}}",
    "{{random::",
    "{{pick::",
    "{{user}}",
    "{{unknown::",
    "{{/",
    "{{#if ",
    "!",
    ".a",
    "$a",
    "a",
    " ",
    "\n",
    "\\{",
    "{",
    "}",
    "<USER>",
    "{{trim}}",
    "{{// ",
    "{{reverse::",
    "é",
];

/// A value of a few hundred kilobytes, so that a handful of reads of it, one in
/// another, reaches the limit.
#[test]
fn nested_macros_stop_at_the_output_limit() {
    let mut held = Map::new();
    held.insert("big".to_owned(), json!("{{user}}é".repeat(30_000)));
    let context = Context {
        user: "Ada".to_owned(),
        original: Some("first".to_owned()),
        ..Context::default()
    };
    for seed in 0..600 {
        let mut dice = Dice::new(seed);
        let text = dice.text(PIECES, 40);
        let mut variables = Variables::new(Some(&held), None);

        let written = soon(&format!("seed {seed}, {text:?}"), || {
            evaluate(&text, &context, &mut variables)
        });

        assert!(written.len() <= MAX_OUTPUT_BYTES, "seed {seed}");
    }

    let text = "{{getvar::big}}".repeat(200);
    let written = soon("the value many times over", || {
        evaluate(&text, &context, &mut Variables::new(Some(&held), None))
    });
    assert!(written.len() > MAX_OUTPUT_BYTES - 4);
    assert!(written.len() <= MAX_OUTPUT_BYTES);
}

#[test]
fn long_runs_of_unfinished_macros_are_read_in_time() {
    for seed in 0..40 {
        let mut dice = Dice::new(seed);
        let unit = dice.text(PIECES, 3);
        let text = unit.repeat(20_000 / unit.len().max(1));

        let written = soon(&format!("seed {seed}, {unit:?} repeated"), || {
            evaluate(&text, &Context::default(), &mut Variables::default())
        });

        assert!(written.len() <= MAX_OUTPUT_BYTES, "seed {seed}");
    }
}
