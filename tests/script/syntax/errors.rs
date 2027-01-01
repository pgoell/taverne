use crate::{parse, parse_strict, problem};
use taverne::extensions::script::parse::Problem;

#[test]
fn a_command_nobody_registered_is_an_error_at_the_slash() {
    let error = parse("/echo a | /nosuch b").expect_err("should not parse");

    assert_eq!(error.problem, Problem::UnknownCommand("nosuch".to_owned()));
    assert_eq!(error.index, 10);
    assert_eq!(
        error.to_string(),
        "unknown command \"/nosuch\" at line 0, column 10"
    );
}

#[test]
fn line_and_column_count_from_zero_as_sillytavern_counts_them() {
    let error = parse("/echo a |\n/pass b |\n/nosuch c").expect_err("should not parse");

    assert_eq!(error.line, 2);
    assert_eq!(error.column, 0);
    assert_eq!(error.index, 20);
}

#[test]
fn a_closure_that_never_closes_is_an_error() {
    assert_eq!(problem("/pass {: /echo a"), Problem::UnclosedClosure);
}

#[test]
fn a_block_comment_that_never_closes_is_an_error() {
    assert_eq!(problem("/* never ends"), Problem::UnclosedBlockComment);
}

#[test]
fn a_comment_needs_a_pipe_even_at_the_end_of_a_script() {
    assert_eq!(problem("/echo a | // the end"), Problem::UnclosedComment);
    assert_eq!(problem("/# lonely"), Problem::UnclosedComment);
}

#[test]
fn a_pipe_inside_a_quoted_value_ends_it_unless_escaping_is_strict() {
    assert_eq!(
        problem("/pass \"has | pipe\""),
        Problem::UnexpectedEndOfQuotedValue
    );
    assert!(parse_strict("/pass \"has | pipe\"").is_ok());
}

#[test]
fn a_quoted_value_that_never_closes_is_an_error() {
    assert_eq!(problem("/pass \"open"), Problem::UnexpectedEndOfQuotedValue);
}

#[test]
fn a_list_that_never_closes_is_an_error() {
    assert_eq!(problem("/add [1, 2"), Problem::UnexpectedEndOfListValue);
}

#[test]
fn parser_flag_with_nothing_to_set_is_an_error() {
    assert_eq!(problem("/parser-flag "), Problem::MissingParserFlag);
}

#[test]
fn a_run_shorthand_that_runs_on_is_an_error() {
    assert_eq!(
        problem("/:label \"stray\""),
        Problem::UnexpectedEndOfCommand(":".to_owned())
    );
}

#[test]
fn closures_nested_past_the_limit_are_an_error_rather_than_a_crash() {
    let deep = format!("/pass {}{}", "{: /pass ".repeat(200), " :}".repeat(200));

    assert_eq!(problem(&deep), Problem::TooDeep);
}

#[test]
fn a_script_holds_only_so_many_macros() {
    let most = 1 << 16;
    assert!(parse(&format!("/echo {}", "{{a}}".repeat(most))).is_ok());
    assert_eq!(
        problem(&format!("/echo {}", "{{a}}".repeat(most + 1))),
        Problem::TooManyMacros
    );
}
