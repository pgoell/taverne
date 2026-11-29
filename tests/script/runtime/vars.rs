use super::{failure, pipe};

/// The three examples of `/let`'s own help text.
#[test]
fn let_declares_a_variable_in_the_current_scope() {
    assert_eq!(pipe("/let x foo bar | /pass {{var::x}}"), "foo bar");
    assert_eq!(pipe("/let key=x foo bar | /pass {{var::x}}"), "foo bar");
    assert_eq!(pipe("/let y | /pass [{{var::y}}]"), "[]");
}

#[test]
fn let_refuses_a_name_the_same_scope_already_holds() {
    let error = failure("/let x 1 | /let x 2");

    assert!(error.to_string().contains("already exists"), "{error}");
}

#[test]
fn let_may_shadow_a_name_a_parent_scope_holds() {
    let script =
        "/let x outer | /run {: /let x inner | /pass {{var::x}} :} | /pass {{pipe}}-{{var::x}}";

    assert_eq!(pipe(script), "inner-outer");
}

/// The three examples of `/var`'s own help text.
#[test]
fn var_reads_and_writes_the_nearest_scope_that_holds_the_name() {
    assert_eq!(pipe("/let x foo | /var x foo bar | /var x"), "foo bar");
    assert_eq!(pipe("/let x foo | /var key=x foo bar | /var x"), "foo bar");
    assert_eq!(
        pipe("/let x {} | /var index=cool as=number x 1337 | /pass {{var::x}}"),
        r#"{"cool":1337}"#
    );
}

#[test]
fn var_writes_through_to_the_scope_that_declared_the_name() {
    let script = "/let x outer | /run {: /var x written :} | /pass {{var::x}}";

    assert_eq!(pipe(script), "written");
}

#[test]
fn var_refuses_a_name_no_scope_holds() {
    assert!(
        failure("/var nope")
            .to_string()
            .contains("no such variable")
    );
    assert!(
        failure("/var nope 1")
            .to_string()
            .contains("no such variable")
    );
}

#[test]
fn var_reads_one_place_of_a_list_or_a_dictionary() {
    assert_eq!(pipe(r#"/let x ["a","b"] | /var index=1 x"#), "b");
    assert_eq!(pipe(r#"/let x {"k":"v"} | /var index=k x"#), "v");
}

#[test]
fn a_variable_that_holds_a_number_reads_back_as_javascript_writes_it() {
    assert_eq!(pipe("/let x 1.50 | /var x"), "1.5");
    assert_eq!(pipe("/let x 1.50 | /pass {{var::x}}"), "1.5");
}

#[test]
fn qr_arg_sets_a_fallback_the_arg_macro_reads() {
    assert_eq!(pipe("/qr-arg x foo | /pass {{arg::x}}"), "foo");
}

#[test]
fn qr_arg_with_a_wildcard_answers_every_argument_name() {
    assert_eq!(
        pipe("/qr-arg * fallback | /pass {{arg::whatever}}"),
        "fallback"
    );
}

#[test]
fn qr_arg_is_read_inside_the_closure_it_was_set_around() {
    assert_eq!(pipe("/qr-arg x foo | /run {: /pass {{arg::x}} :}"), "foo");
}

#[test]
fn closure_serialize_answers_the_closures_own_source() {
    assert_eq!(
        pipe("/closure-serialize {: /pass inside :}"),
        " /pass inside "
    );
}

#[test]
fn closure_serialize_refuses_anything_but_a_closure() {
    assert!(
        failure("/closure-serialize text")
            .to_string()
            .contains("must be a closure")
    );
}

#[test]
fn closure_deserialize_reads_a_closure_back_from_text() {
    let script = "/let source {: /pass revived :} | /closure-serialize {{var::source}} | /closure-deserialize {{pipe}} | /pass {{pipe}}";

    assert_eq!(pipe(script), "[Closure]");
    assert_eq!(
        pipe("/let f {: /closure-deserialize \"/pass revived\" :} | /run f | /run {{pipe}}"),
        "revived"
    );
}

#[test]
fn closure_deserialize_names_the_line_and_column_of_text_it_cannot_read() {
    let error = failure("/closure-deserialize \"/nope here\"");

    assert_eq!(error.position(), Some((1, 1)));
}
