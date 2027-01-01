use taverne::prompt::macros::context::variables::Variables;
use taverne::prompt::macros::engine::evaluate;

use crate::{check, fixture};

/// `{{if}}` and `{{else}}`, with the output SillyTavern 1.19.0's own engine
/// gives for the same input and the same values.
///
/// A condition is false when it comes out empty or reads as `off`, `false` or
/// `0`. A name the registry knows is read through the macro it names, `.name`
/// and `$name` through the variable stores, and a leading `!` turns the answer
/// around.
const CONDITIONS: &[(&str, &str, &str)] = &[
    ("a true condition", "{{if 1}}yes{{else}}no{{/if}}", "yes"),
    ("a false condition", "{{if 0}}yes{{else}}no{{/if}}", "no"),
    ("off is false", "[{{if off}}yes{{/if}}]", "[]"),
    ("false is false", "[{{if false}}yes{{/if}}]", "[]"),
    ("on is true", "{{if on}}yes{{/if}}", "yes"),
    (
        "a word that is no boolean is true",
        "{{if maybe}}yes{{/if}}",
        "yes",
    ),
    (
        "a macro name is read through the macro",
        "{{if description}}has one{{else}}none{{/if}}",
        "has one",
    ),
    (
        "a macro name that reads nothing is false",
        "{{if noop}}yes{{else}}no{{/if}}",
        "no",
    ),
    (
        "! turns the answer around",
        "{{if !description}}none{{else}}has one{{/if}}",
        "has one",
    ),
    (
        "a nested macro is resolved first",
        "{{if {{getvar::flag}}}}on{{else}}off{{/if}}",
        "off",
    ),
    (
        "a local variable shorthand",
        "[{{if .mood}}warm{{else}}cold{{/if}}]",
        "[cold]",
    ),
    (
        "a local variable shorthand that is set",
        "{{setvar::mood::warm}}{{if .mood}}{{getvar::mood}}{{else}}cold{{/if}}",
        "warm",
    ),
    (
        "a global variable shorthand",
        "{{setglobalvar::flag::1}}[{{if $flag}}on{{else}}off{{/if}}]",
        "[on]",
    ),
    (
        "no else branch and a false condition",
        "[{{if 0}}yes{{/if}}]",
        "[]",
    ),
    (
        "the inline form, which needs no closing tag",
        "{{if::1::inline yes}}",
        "inline yes",
    ),
    (
        "an {{else}} outside an {{if}} writes nothing",
        "[{{else}}]",
        "[]",
    ),
    (
        "the inner {{if}} keeps its own {{else}}",
        "{{if 1}}{{if 0}}inner{{else}}outer else{{/if}}{{else}}no{{/if}}",
        "outer else",
    ),
    (
        "a condition the macro never got stays in the text",
        "[{{if}}yes{{/if}}]",
        "[{{if}}yes{{/if}}]",
    ),
    (
        "the branch is trimmed and loses its indentation",
        "{{if 1}}\n   padded\n{{/if}}",
        "padded",
    ),
    (
        "the # flag keeps the branch as it was written",
        "{{#if 1}}\n   padded\n{{/if}}",
        "\n   padded\n",
    ),
];

#[test]
fn every_condition_chooses_the_branch_sillytavern_chooses() {
    check(CONDITIONS);
}

/// The reason `{{if}}` is handed its branches as they were written: a macro in
/// the branch that loses must not run at all. SillyTavern asks for the same
/// with `delayArgResolution`.
#[test]
fn only_the_branch_that_is_kept_runs_its_macros() {
    let mut variables = Variables::default();

    let got = evaluate(
        "{{if 0}}{{setvar::a::1}}{{else}}x{{/if}}[{{getvar::a}}]",
        &fixture(),
        &mut variables,
    );

    assert_eq!(got, "x[]");
    assert!(variables.chat().is_empty());
}

#[test]
fn the_branch_that_is_kept_runs_its_macros() {
    let mut variables = Variables::default();

    let got = evaluate(
        "{{if 1}}{{setvar::a::1}}kept{{else}}{{setvar::b::2}}{{/if}}[{{getvar::a}}][{{getvar::b}}]",
        &fixture(),
        &mut variables,
    );

    assert_eq!(got, "kept[1][]");
    assert_eq!(variables.chat()["a"], "1");
}

/// Only the condition as it was written names a macro or a variable. What a
/// macro in it answers is a value, which a user or a card may have made look
/// like a name.
#[test]
fn a_condition_that_resolves_to_a_name_is_not_read_through_it() {
    for (value, wanted) in [
        (".unset", "yes"),
        ("$unset", "yes"),
        ("noop", "yes"),
        ("off", "no"),
        ("", "no"),
    ] {
        let text = format!(
            "{{{{setvar::held::{value}}}}}{{{{if {{{{getvar::held}}}}}}}}yes{{{{else}}}}no{{{{/if}}}}"
        );
        assert_eq!(
            evaluate(&text, &fixture(), &mut Variables::default()),
            wanted,
            "{value}"
        );
    }
}
