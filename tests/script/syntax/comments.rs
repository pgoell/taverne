use crate::{named, parse, unnamed};
use taverne::extensions::script::parse::Kind;

#[test]
fn both_comment_forms_run_to_the_next_pipe_and_leave_no_step() {
    let slashes = parse("/echo a | // commentary | /echo b").unwrap();
    let hash = parse("/echo a | /# commentary | /echo b").unwrap();

    for script in [&slashes, &hash] {
        assert_eq!(script.executors.len(), 2);
        assert_eq!(unnamed(script, 0), ["a"]);
        assert_eq!(unnamed(script, 1), ["b"]);
    }
}

#[test]
fn a_comment_inside_an_argument_is_just_text() {
    let script = parse("/echo trailing // commentary").unwrap();

    assert_eq!(unnamed(&script, 0), ["trailing // commentary"]);
}

#[test]
fn a_block_comment_runs_to_its_closing_bar_and_may_nest() {
    let script = parse("/* outer /* inner *| still outer *| /echo after").unwrap();

    assert_eq!(script.executors.len(), 1);
    assert_eq!(unnamed(&script, 0), ["after"]);
}

#[test]
fn a_breakpoint_needs_a_pipe_to_be_one() {
    let marked = parse("/breakpoint | /echo x").unwrap();
    let plain = parse("/breakpoint").unwrap();

    assert_eq!(marked.executors[0].kind, Kind::BreakPoint);
    assert_eq!(marked.executors[0].name, "breakpoint");
    assert_eq!(marked.executors[0].span, 0..11);
    assert_eq!(plain.executors[0].kind, Kind::Command);
}

#[test]
fn a_break_takes_an_optional_value_to_pass_down_the_pipe() {
    let bare = parse("/break | /echo x").unwrap();
    let valued = parse("/break 7 | /echo x").unwrap();

    assert_eq!(bare.executors[0].kind, Kind::Break);
    assert!(bare.executors[0].unnamed.is_empty());
    assert_eq!(valued.executors[0].kind, Kind::Break);
    assert_eq!(unnamed(&valued, 0), ["7"]);
}

#[test]
fn a_break_at_the_end_of_a_closure_still_reads() {
    let script = parse("/pass {: /echo a | /break :}").unwrap();
    let closure = crate::inner(&script, 0);

    assert_eq!(closure.executors.len(), 2);
    assert_eq!(closure.executors[1].kind, Kind::Break);
}

#[test]
fn the_run_shorthand_names_what_it_runs_and_takes_named_arguments() {
    let quoted = parse("/:\"Set.Label\" arg=1 | /echo x").unwrap();
    let bare = parse("/:myClosure | /echo x").unwrap();

    assert_eq!(quoted.executors[0].kind, Kind::Run);
    assert_eq!(quoted.executors[0].name, ":");
    assert_eq!(unnamed(&quoted, 0), ["Set.Label"]);
    assert_eq!(
        named(&quoted, 0),
        [("arg".to_owned(), Some("1".to_owned()))]
    );
    assert_eq!(unnamed(&bare, 0), ["myClosure"]);
}

#[test]
fn a_breakpoint_leaves_a_double_pipe_marker_for_the_next_command() {
    let script = parse("/echo a || /breakpoint | /echo b").unwrap();

    assert!(script.executors[0].inject_pipe);
    assert!(!script.executors[2].inject_pipe);
}

#[test]
fn the_run_shorthand_clears_a_double_pipe_marker() {
    let script = parse("/echo a || /:label | /echo b").unwrap();

    assert!(script.executors[1].inject_pipe);
    assert!(script.executors[2].inject_pipe);
}
