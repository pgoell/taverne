use taverne::prompt::macros::context::variables::Variables;
use taverne::prompt::macros::engine::evaluate;

use crate::{fixture, legacy};

/// One text, what each of SillyTavern 1.19.0's two engines makes of it, and
/// what each store holds afterwards.
struct Row {
    shows: &'static str,
    input: &'static str,
    current: &'static str,
    legacy: &'static str,
}

/// Texts the two engines disagree on, with both outputs read off SillyTavern
/// 1.19.0 itself: the current engine over
/// `public/scripts/macros/{engine,definitions}`, and the legacy engine over
/// `evaluateMacros` of `public/scripts/macros.js` with `variables.js` and
/// `instruct-mode.js` behind it, both run with the globals they touch replaced
/// by this file's fixture.
///
/// The first three rows are the ordering a preset written for the legacy engine
/// relies on: every write of a variable happened before any read of one,
/// whatever order the calls stood in. The last is the other half of that
/// engine's shape: a macro that writes a macro had it resolved, because the
/// pass that knew the name had not run yet.
const ROWS: &[Row] = &[
    Row {
        shows: "a read before the write that fills it",
        input: "{{getvar::mood}}|{{setvar::mood::warm}}{{getvar::mood}}",
        current: "|warm",
        legacy: "warm|warm",
    },
    Row {
        shows: "a read of a name the text sets later",
        input: "[{{getvar::turns}}]{{setvar::turns::7}}",
        current: "[]",
        legacy: "[7]",
    },
    Row {
        shows: "counting up before the value is stored",
        input: "{{incvar::n}}{{setvar::n::5}}[{{getvar::n}}]",
        current: "1[5]",
        legacy: "6[6]",
    },
    Row {
        shows: "an instruct sequence that holds a macro of its own",
        input: "{{instructAssistantPrefix}} hi",
        current: "### {{char}}: hi",
        legacy: "### Bob: hi",
    },
];

#[test]
fn the_two_engines_differ_where_sillytavern_differs() {
    let instruct = taverne::prompt::template::instruct::Instruct {
        output_sequence: "### {{char}}:".to_owned(),
        ..fixture().instruct.expect("the fixture holds a template")
    };
    let current = taverne::prompt::macros::context::Context {
        instruct: Some(instruct.clone()),
        ..fixture()
    };
    let legacy = taverne::prompt::macros::context::Context {
        instruct: Some(instruct),
        ..legacy()
    };

    let wrong: Vec<String> = ROWS
        .iter()
        .filter_map(|row| {
            let under_current = evaluate(row.input, &current, &mut Variables::default());
            let under_legacy = evaluate(row.input, &legacy, &mut Variables::default());
            if under_current == row.current && under_legacy == row.legacy {
                return None;
            }
            Some(format!(
                "{}\n  {:?}\n  current want {:?} got {:?}\n  legacy  want {:?} got {:?}",
                row.shows, row.input, row.current, under_current, row.legacy, under_legacy,
            ))
        })
        .collect();

    assert!(
        wrong.is_empty(),
        "{} of {} rows differ:\n{}",
        wrong.len(),
        ROWS.len(),
        wrong.join("\n"),
    );
}

/// What the two engines agree on, so that choosing the legacy rules does not
/// quietly change a text that reads the same under both.
#[test]
fn a_text_without_an_order_to_it_reads_the_same_under_both() {
    let same = [
        "{{user}} meets {{char}}.",
        "{{setvar::mood::warm}}[{{getvar::mood}}]",
        "{{description}} {{personality}}",
        "a{{newline}}b{{noop}}{{// a note}}",
        "{{reverse::ab}} {{space}} {{maxContext}}",
    ];
    for input in same {
        let under_current = evaluate(input, &fixture(), &mut Variables::default());
        let under_legacy = evaluate(input, &legacy(), &mut Variables::default());
        assert_eq!(under_current, under_legacy, "for {input:?}");
    }
}

/// The legacy rules also have to leave the stores where the current rules leave
/// them, for every row above, because a preset that switches engines keeps its
/// chat.
#[test]
fn the_legacy_rules_write_the_store_sillytavern_writes() {
    let mut variables = Variables::default();

    let got = evaluate(
        "{{incvar::n}}{{setvar::n::5}}[{{getvar::n}}]",
        &legacy(),
        &mut variables,
    );

    assert_eq!(got, "6[6]");
    assert_eq!(variables.chat()["n"], 6);
}

/// SillyTavern's legacy engine had no `{{if}}`, so what it does with one is
/// taverne's choice: the condition and the kept branch each follow the legacy
/// rules within their own text.
#[test]
fn the_legacy_rules_hold_inside_a_kept_branch() {
    let cases = [
        (
            "{{if::1}}[{{getvar::n}}]{{setvar::n::5}}{{/if}}",
            "[]",
            "[5]",
        ),
        (
            "{{if::{{getvar::n}}{{setvar::n::1}}}}yes{{else}}no{{/if}}",
            "no",
            "yes",
        ),
    ];
    for (input, current, legacy_out) in cases {
        let under_current = evaluate(input, &fixture(), &mut Variables::default());
        let under_legacy = evaluate(input, &legacy(), &mut Variables::default());
        assert_eq!(under_current, current, "current, for {input:?}");
        assert_eq!(under_legacy, legacy_out, "legacy, for {input:?}");
    }
}
