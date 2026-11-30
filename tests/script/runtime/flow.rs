use taverne::extensions::script::run::error::Error;

use super::{failure, pipe, ran};

#[test]
fn abort_ends_the_run_with_its_message() {
    let error = failure("/pass one | /abort out of tea | /pass two");

    assert_eq!(error.to_string(), "out of tea");
    assert!(
        matches!(error, Error::Aborted { quiet: true, .. }),
        "{error:?}"
    );
}

#[test]
fn abort_without_a_reason_says_so_itself() {
    assert_eq!(failure("/abort").to_string(), "/abort command executed");
}

#[test]
fn abort_quiet_off_asks_for_the_reason_to_be_shown() {
    let error = failure("/abort quiet=false loudly");

    assert!(
        matches!(error, Error::Aborted { quiet: false, .. }),
        "{error:?}"
    );
}

#[test]
fn abort_inside_a_closure_ends_the_whole_run() {
    let error = failure("/times 5 {: /abort deep :} | /pass never");

    assert_eq!(error.to_string(), "deep");
}

#[test]
fn pass_hands_its_argument_on_unchanged() {
    assert_eq!(pipe("/pass Hello world"), "Hello world");
    assert_eq!(pipe("/return Hello world"), "Hello world");
}

#[test]
fn delay_waits_and_leaves_the_pipe_empty() {
    assert_eq!(pipe("/pass kept | /delay 1"), "");
    assert_eq!(pipe("/wait 1"), "");
    assert_eq!(pipe("/sleep 1"), "");
}

#[test]
fn if_runs_the_branch_the_rule_picks() {
    assert_eq!(
        pipe("/let score 11 | /if left=score right=10 rule=gte {: /pass win :}"),
        "win"
    );
    assert_eq!(
        pipe("/let score 2 | /if left=score right=10 rule=gte {: /pass win :}"),
        ""
    );
}

#[test]
/// Every named argument stands before the unnamed one, `else=` among them,
/// because SillyTavern's parser stops reading named arguments once the
/// unnamed argument begins.
fn if_takes_else_when_the_rule_does_not_hold() {
    let script = "/if left=3 right=4 rule=gt else={: /pass small :} {: /pass big :}";

    assert_eq!(pipe(script), "small");
    assert_eq!(
        pipe("/if left=4 right=3 rule=gt else={: /pass small :} {: /pass big :}"),
        "big"
    );
}

#[test]
fn if_defaults_to_eq_and_compares_text_ignoring_case() {
    assert_eq!(pipe("/if left=Tree right=tree {: /pass same :}"), "same");
    assert_eq!(
        pipe("/if left=\"a tree here\" rule=in right=tree {: /pass found :}"),
        "found"
    );
    assert_eq!(
        pipe("/if left=\"a tree here\" rule=nin right=bush {: /pass missing :}"),
        "missing"
    );
}

#[test]
fn if_with_no_right_operand_tests_the_left_one_for_truth() {
    assert_eq!(pipe("/if left=something {: /pass truthy :}"), "truthy");
    assert_eq!(pipe("/if left=0 {: /pass truthy :}"), "");
    assert_eq!(pipe("/if left=off {: /pass truthy :}"), "");
    assert_eq!(pipe("/if left=0 rule=not {: /pass falsy :}"), "falsy");
}

#[test]
fn if_refuses_a_rule_that_needs_a_right_operand_without_one() {
    let error = failure("/if left=1 rule=gt {: /pass never :}");

    assert!(error.to_string().contains("truthy check"), "{error}");
}

#[test]
fn if_reads_an_operand_that_names_a_variable() {
    assert_eq!(
        pipe("/let object tree | /if left=tree right={{var::object}} {: /pass same :}"),
        "same"
    );
}

#[test]
fn if_runs_subcommands_written_as_text() {
    assert_eq!(pipe("/if left=1 right=1 \"/pass quoted\""), "quoted");
}

#[test]
fn while_runs_its_body_until_the_rule_fails() {
    let script = "/let i 0 | /while left=i right=3 rule=lt {: /var i {: /add {{var::i}} 1 :}() :} | /pass {{var::i}}";

    assert_eq!(pipe(script), "3");
}

#[test]
fn while_stops_at_a_hundred_passes_unless_the_guard_is_off() {
    let counting = "/let i 0 | /while left=i right=1000 rule=lt {: /var i {: /add {{var::i}} 1 :}() :} | /pass {{var::i}}";

    assert_eq!(pipe(counting), "100");
    assert_eq!(
        pipe(&counting.replace("/while left=i", "/while guard=off left=i")),
        "1000"
    );
}

#[test]
fn break_leaves_a_while_loop() {
    let script = "/let i 0 | /while left=1 right=1 {: /var i {: /add {{var::i}} 1 :}() | /break :} | /pass {{var::i}}";

    assert_eq!(pipe(script), "1");
}

#[test]
fn break_carries_a_value_out_of_the_closure() {
    assert_eq!(pipe("/times 3 {: /break early :}"), "early");
}

#[test]
fn break_ends_the_closure_it_stands_in_and_not_the_run() {
    assert_eq!(
        pipe("/times 2 {: /break stopped :} | /pass after {{pipe}}"),
        "after stopped"
    );
}

#[test]
fn times_runs_its_body_that_many_times_and_counts_from_zero() {
    let script = "/let seen start | /times 4 {: /var seen {: /pass {{var::seen}}-{{timesIndex}} :}() :} | /pass {{var::seen}}";

    assert_eq!(pipe(script), "start-0-1-2-3");
}

#[test]
fn times_stops_at_a_hundred_passes_unless_the_guard_is_off() {
    let counting =
        "/let i 0 | /times 500 {: /var i {: /add {{var::i}} 1 :}() :} | /pass {{var::i}}";

    assert_eq!(pipe(counting), "100");
    assert_eq!(
        pipe(&counting.replace("/times 500", "/times guard=off 500")),
        "500"
    );
}

#[test]
fn times_with_no_repeats_runs_nothing() {
    assert_eq!(pipe("/times 0 {: /pass ran :}"), "");
}

#[test]
fn run_calls_a_closure_a_scope_variable_holds() {
    assert_eq!(pipe("/let f {: /pass called :} | /call f"), "called");
    assert_eq!(pipe("/let f {: /pass called :} | /exec f"), "called");
}

#[test]
fn run_refuses_a_name_that_holds_no_closure() {
    assert!(
        failure("/let x 1 | /run x")
            .to_string()
            .contains("is not callable")
    );
}

#[test]
fn run_takes_a_name_no_scope_holds_for_a_quick_replys() {
    assert!(
        failure("/run nothing")
            .to_string()
            .contains("Error running Quick Reply \"nothing\"")
    );
}

#[test]
fn a_run_sends_no_event_of_its_own() {
    assert!(ran("/pass quiet").events.is_empty());
}
