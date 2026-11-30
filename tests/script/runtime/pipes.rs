use serde_json::json;
use taverne::extensions::script::run::error::Error;
use taverne::prompt::macros::context::Context;
use taverne::prompt::macros::context::variables::Variables;

use super::{chat_variable, failure, pipe, ran, with};

#[test]
fn the_done_when_script_of_the_issue_ends_with_yes() {
    let script = "/let x 2 | /mul {{var::x}} 3 | /if left={{pipe}} rule=eq right=6 {: /pass yes :}";

    assert_eq!(pipe(script), "yes");
}

#[test]
fn a_command_given_no_unnamed_argument_is_handed_the_pipe() {
    assert_eq!(pipe("/pass 7 | /add"), "7");
    assert_eq!(pipe("/pass abc | /upper"), "ABC");
    assert_eq!(pipe("/pass 7 | /add {{pipe}} 1"), "8");
}

/// A command written with an unnamed argument of its own is not handed the
/// pipe, so `/add 1` after `/pass 7` sums one value and not two.
#[test]
fn a_command_with_an_argument_of_its_own_keeps_the_pipe_out() {
    assert_eq!(pipe("/pass 7 | /add 1"), "1");
}

#[test]
fn a_double_pipe_keeps_the_value_from_the_next_command() {
    assert_eq!(pipe("/pass 7 || /pass {{pipe}}"), "7");
    assert_eq!(pipe("/pass 7 || /upper abc"), "ABC");
}

#[test]
fn the_pipe_starts_empty() {
    assert_eq!(pipe("/pass {{pipe}}"), "");
    assert_eq!(pipe("/upper"), "");
}

#[test]
fn a_macro_in_an_argument_is_resolved_afresh_on_every_pass() {
    let script = "/let i 0 | /times 3 {: /var i {: /add {{var::i}} 1 :}() | /pass {{var::i}} :}";

    assert_eq!(pipe(script), "3");
}

#[test]
fn the_ordinary_macros_resolve_against_the_run_context() {
    let context = Context {
        user: "Ada".to_owned(),
        char: "Bob".to_owned(),
        ..Context::default()
    };

    let ran = with(
        "/pass {{user}} meets {{char}}",
        &context,
        Variables::default(),
    );

    assert_eq!(ran.pipe.unwrap(), "Ada meets Bob");
}

#[test]
fn a_chat_variable_a_card_wrote_is_what_getvar_reads() {
    let ran = with(
        "/pass {{getvar::mood}}",
        &Context::default(),
        chat_variable("mood", json!("warm")),
    );

    assert_eq!(ran.pipe.unwrap(), "warm");
}

#[test]
fn setvar_in_an_argument_writes_through_the_store_the_macros_share() {
    let ran = ran("/pass {{setvar::mood::warm}}{{getvar::mood}}");

    assert_eq!(ran.pipe.unwrap(), "warm");
    assert_eq!(ran.variables.chat()["mood"], "warm");
}

#[test]
fn a_macro_nested_in_another_runs_once() {
    let ran = ran("/pass {{getvar::{{incvar::n}}}}");

    ran.pipe.unwrap();
    assert_eq!(ran.variables.chat()["n"], 1);
}

#[test]
fn a_scope_variable_nested_in_a_macro_reads_the_scope() {
    let ran = ran("/let x warm | /pass {{setvar::mood::{{var::x}}}}{{getvar::mood}}");

    assert_eq!(ran.pipe.unwrap(), "warm");
}

#[test]
fn a_scope_value_inside_a_macro_is_not_read_as_macros() {
    let ran = ran(r"/let x \{\{incvar::n\}\} | /pass {{setvar::k::{{var::x}}}}{{getvar::k}}");

    assert_eq!(ran.pipe.unwrap(), "{{incvar::n}}");
    assert!(ran.variables.chat().get("n").is_none());
}

#[test]
fn a_scope_value_of_closing_braces_does_not_end_the_macro() {
    let ran = ran(r"/let x \}\} | /pass {{setvar::k::{{var::x}}}}[{{getvar::k}}]");

    assert_eq!(ran.pipe.unwrap(), "[}}]");
}

#[test]
fn a_scope_variable_is_not_a_chat_variable() {
    let ran = ran("/let x 2 | /pass {{var::x}}-{{getvar::x}}");

    assert_eq!(ran.pipe.unwrap(), "2-");
    assert!(ran.variables.chat().is_empty());
}

#[test]
fn an_unknown_scope_variable_reads_as_nothing() {
    assert_eq!(pipe("/pass [{{var::nope}}]"), "[]");
}

#[test]
fn a_parse_error_names_its_line_and_column() {
    let error = failure("/pass one\n| /nope two");

    assert!(matches!(error, Error::Unreadable(_)), "{error:?}");
    assert_eq!(error.position(), Some((2, 3)));
    assert!(
        error.to_string().contains("unknown command \"/nope\""),
        "{error}"
    );
}

#[test]
fn a_command_that_refuses_names_itself_and_where_it_stands() {
    let error = failure("/pass one\n| /test green");

    let spot = error.spot().expect("a place");
    assert_eq!(spot.command, "test");
    assert_eq!(error.position(), Some((2, 3)));
}

#[test]
fn a_comment_runs_nothing_and_leaves_the_pipe_alone() {
    assert_eq!(pipe("/pass kept |// a note |/pass {{pipe}}"), "kept");
    assert_eq!(pipe("/pass kept |/# another |/pass {{pipe}}"), "kept");
}

#[test]
fn a_closure_is_a_value_until_it_is_called() {
    assert_eq!(
        pipe("/let f {: /pass inside :} | /pass {{pipe}}"),
        "[Closure]"
    );
    assert_eq!(pipe("/let f {: /pass inside :} | /run f"), "inside");
    assert_eq!(pipe("/pass {: /pass inside :}()"), "inside");
}

#[test]
fn a_closure_declares_parameters_with_defaults() {
    assert_eq!(pipe("/let f {: a=1 /pass {{var::a}} :} | /run f"), "1");
    assert_eq!(pipe("/let f {: a=1 /pass {{var::a}} :} | /run a=9 f"), "9");
}

#[test]
fn a_parameters_default_reads_the_closures_own_scope_and_a_given_value_the_callers() {
    assert_eq!(
        pipe("/let f {: a=1 b={{var::a}} /pass {{var::b}} :} | /run f"),
        "1"
    );
    let shadowing = "/let x outer | /let f {: x={{var::x}} /pass {{var::x}} :} | ";

    assert_eq!(pipe(&format!("{shadowing}/run f")), "outer");
    assert_eq!(pipe(&format!("{shadowing}/run x=given f")), "given");
}

#[test]
fn the_run_shorthand_calls_a_closure_a_variable_holds() {
    assert_eq!(pipe("/let f {: /pass shorthand :} | /:f"), "shorthand");
}

#[test]
fn a_value_a_command_cannot_return_as_text_goes_down_the_pipe_as_json() {
    assert_eq!(pipe("/array-wrap one | /pass {{pipe}}"), "[\"one\"]");
}
