use crate::{named, parse, unnamed};
use taverne::extensions::script::parse::Kind;

#[test]
fn a_pipe_separates_two_commands_and_passes_the_result_on() {
    let script = parse("/echo abc | /echo def").unwrap();

    assert_eq!(script.executors.len(), 2);
    assert_eq!(script.executors[0].name, "echo");
    assert_eq!(unnamed(&script, 0), ["abc"]);
    assert_eq!(unnamed(&script, 1), ["def"]);
    assert!(script.executors.iter().all(|step| step.inject_pipe));
}

#[test]
fn a_double_pipe_keeps_the_result_out_of_the_next_command() {
    let script = parse("/echo Hello || /pass {{pipe}}").unwrap();

    assert!(script.executors[0].inject_pipe);
    assert!(!script.executors[1].inject_pipe);
    assert_eq!(unnamed(&script, 1), ["{{pipe}}"]);
}

#[test]
fn every_executor_knows_where_it_was_written() {
    let script = parse("/echo abc | /echo def").unwrap();

    assert_eq!(script.executors[0].span, 0..10);
    assert_eq!(script.executors[1].span, 12..21);
    assert_eq!(script.executors[0].kind, Kind::Command);
}

#[test]
fn named_arguments_keep_their_order_and_a_bare_key_has_no_value() {
    let script = parse("/replace mode=regex pattern=\"/blue/gi\" replacer= x").unwrap();

    assert_eq!(
        named(&script, 0),
        [
            ("mode".to_owned(), Some("regex".to_owned())),
            ("pattern".to_owned(), Some("/blue/gi".to_owned())),
            ("replacer".to_owned(), None),
        ]
    );
    assert_eq!(unnamed(&script, 0), ["x"]);
}

#[test]
fn an_unnamed_argument_without_splitting_stays_one_trimmed_value() {
    let script = parse("/pass  Blue house and blue car  ").unwrap();

    assert_eq!(unnamed(&script, 0), ["Blue house and blue car"]);
}

#[test]
fn a_command_that_splits_takes_every_word_as_a_value() {
    let script = parse("/add 10 i 30 j").unwrap();

    assert_eq!(unnamed(&script, 0), ["10", "i", "30", "j"]);
}

#[test]
fn a_split_count_takes_that_many_words_and_leaves_the_rest_whole() {
    let script = parse("/let x foo bar").unwrap();

    assert_eq!(unnamed(&script, 0), ["x", "foo bar"]);
}

#[test]
fn a_list_survives_splitting_as_one_value() {
    let script = parse("/add [\"count\", 15, 2, \"i\"]").unwrap();

    assert_eq!(unnamed(&script, 0), ["[\"count\", 15, 2, \"i\"]"]);
}

#[test]
fn a_quoted_value_loses_its_quotes_unless_the_command_keeps_them() {
    let kept = parse("/echo \"quoted stays\"").unwrap();
    let dropped = parse("/pass \"quoted goes\"").unwrap();

    assert_eq!(unnamed(&kept, 0), ["\"quoted stays\""]);
    assert_eq!(unnamed(&dropped, 0), ["quoted goes"]);
}

#[test]
fn raw_off_makes_a_command_that_keeps_quotes_drop_them() {
    let script = parse("/echo raw=off \"q\"").unwrap();

    assert_eq!(unnamed(&script, 0), ["q"]);
}

#[test]
fn a_quoted_word_past_the_split_count_loses_its_quotes() {
    let script = parse("/times 4 \"/echo {{timesIndex}}\"").unwrap();

    assert_eq!(unnamed(&script, 0), ["4", "/echo {{timesIndex}}"]);
}

#[test]
fn whitespace_alone_is_no_unnamed_argument() {
    let script = parse("/echo  \t  | /pass").unwrap();

    assert!(script.executors[0].unnamed.is_empty());
    assert!(script.executors[1].unnamed.is_empty());
}

#[test]
fn macros_stay_in_the_text_and_are_marked_where_they_stand() {
    let script = parse("/echo {{reverse::Hey {{user}}}}").unwrap();
    let taverne::extensions::script::parse::Value::Text { text, macros, span } =
        &script.executors[0].unnamed[0]
    else {
        panic!("expected text")
    };

    assert_eq!(text, "{{reverse::Hey {{user}}}}");
    assert_eq!(macros, &[6..31, 21..29]);
    assert_eq!(span, &(6..31));
}

#[test]
fn a_pipe_inside_a_macro_does_not_end_the_command() {
    let script = parse("/echo a {{random::x|y}} b").unwrap();

    assert_eq!(script.executors.len(), 1);
    assert_eq!(unnamed(&script, 0), ["a {{random::x|y}} b"]);
}

#[test]
fn text_that_is_no_command_is_dropped() {
    let script = parse("hello there | /echo x").unwrap();

    assert_eq!(script.executors.len(), 1);
    assert_eq!(unnamed(&script, 0), ["x"]);
}

#[test]
fn the_script_keeps_its_whole_text() {
    let script = parse("/echo a | /echo b").unwrap();

    assert_eq!(script.raw_text(), "/echo a | /echo b");
    assert_eq!(script.span, 0..17);
    assert!(!script.execute_now);
}

#[test]
fn a_macro_that_never_closes_runs_to_the_end_of_the_text() {
    let script = parse("/echo {{a {{b}} {{c").unwrap();
    let taverne::extensions::script::parse::Value::Text { macros, .. } =
        &script.executors[0].unnamed[0]
    else {
        panic!("expected text")
    };

    assert_eq!(macros, &[6..19, 10..15, 16..19]);
}
