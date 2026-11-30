use crate::{parse, parse_strict, unnamed};

/// The four examples SillyTavern's own `testSymbol` documents for `STRICT_ESCAPING`.
#[test]
fn strict_escaping_pairs_backslashes_and_lets_the_last_one_escape_the_pipe() {
    let one = parse_strict(r"/echo abc \| /echo def").unwrap();
    assert_eq!(one.executors.len(), 1);
    assert_eq!(unnamed(&one, 0), ["abc | /echo def"]);

    let two = parse_strict(r"/echo abc \\| /echo def").unwrap();
    assert_eq!(unnamed(&two, 0), [r"abc \"]);
    assert_eq!(unnamed(&two, 1), ["def"]);

    let three = parse_strict(r"/echo abc \\\| /echo def").unwrap();
    assert_eq!(three.executors.len(), 1);
    assert_eq!(unnamed(&three, 0), [r"abc \| /echo def"]);

    let four = parse_strict(r"/echo abc \\\\| /echo def").unwrap();
    assert_eq!(unnamed(&four, 0), [r"abc \\"]);
    assert_eq!(unnamed(&four, 1), ["def"]);
}

#[test]
fn without_strict_escaping_one_backslash_escapes_and_the_rest_is_text() {
    let one = parse(r"/echo abc \| /echo def").unwrap();
    assert_eq!(unnamed(&one, 0), ["abc | /echo def"]);

    let two = parse(r"/echo abc \\| /echo def").unwrap();
    assert_eq!(two.executors.len(), 1);
    assert_eq!(unnamed(&two, 0), [r"abc \| /echo def"]);
}

#[test]
fn a_backslash_before_anything_but_a_delimiter_stays_in_the_text() {
    let script = parse(r"/setvar key=x \{\{lastMessageId}}").unwrap();

    assert_eq!(unnamed(&script, 0), [r"\{\{lastMessageId}}"]);
}

#[test]
fn a_closure_start_can_be_escaped_inside_a_value() {
    let script = parse(r"/pass \{: not a closure").unwrap();

    assert_eq!(unnamed(&script, 0), ["{: not a closure"]);
}

#[test]
fn a_quote_can_be_escaped_inside_a_quoted_value() {
    let script = parse(r#"/pass "say \"hi\"" "#).unwrap();

    assert_eq!(unnamed(&script, 0), [r#"say "hi""#]);
}

#[test]
fn a_parser_flag_changes_how_the_rest_is_read_and_leaves_no_step() {
    let loose = parse(r"/echo a\\| /echo b").unwrap();
    let strict = parse(r"/parser-flag STRICT_ESCAPING | /echo a\\| /echo b").unwrap();

    assert_eq!(loose.executors.len(), 1);
    assert_eq!(unnamed(&loose, 0), [r"a\| /echo b"]);

    assert_eq!(strict.executors.len(), 2);
    assert_eq!(strict.executors[0].name, "echo");
    assert_eq!(unnamed(&strict, 0), [r"a\"]);
    assert_eq!(unnamed(&strict, 1), ["b"]);
}

#[test]
fn every_executor_records_the_flags_it_was_read_under() {
    let script = parse("/echo a | /parser-flag STRICT_ESCAPING | /echo b").unwrap();

    assert!(!script.executors[0].flags.strict_escaping);
    assert!(script.executors[1].flags.strict_escaping);
}

#[test]
fn a_parser_flag_can_be_turned_off_again() {
    let text = "/parser-flag REPLACE_GETVAR | /echo a | /parser-flag REPLACE_GETVAR off | /echo b";
    let script = parse(text).unwrap();

    assert!(script.executors[0].flags.replace_getvar);
    assert!(!script.executors[1].flags.replace_getvar);
}

#[test]
fn a_state_that_is_not_a_true_word_turns_the_flag_off() {
    let script = parse("/parser-flag STRICT_ESCAPING yes | /echo a").unwrap();

    assert!(!script.executors[0].flags.strict_escaping);
}

#[test]
fn a_flag_nobody_knows_is_ignored() {
    let script = parse("/parser-flag NOPE | /echo a").unwrap();

    assert_eq!(script.executors.len(), 1);
    assert_eq!(
        script.executors[0].flags,
        taverne::extensions::script::parse::Flags::default()
    );
}

#[test]
fn parser_flag_without_the_space_is_an_ordinary_command() {
    let script = parse("/parser-flag").unwrap();

    assert_eq!(script.executors.len(), 1);
    assert_eq!(script.executors[0].name, "parser-flag");
}

#[test]
fn strict_escaping_lets_a_quoted_value_hold_a_pipe() {
    let script = parse_strict("/pass \"has | pipe\"").unwrap();

    assert_eq!(unnamed(&script, 0), ["has | pipe"]);
}
