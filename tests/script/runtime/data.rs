use super::pipe;

#[test]
fn len_answers_how_long_a_string_a_list_or_a_dictionary_is() {
    assert_eq!(pipe("/len abcde"), "5");
    assert_eq!(pipe("/length abcde"), "5");
    assert_eq!(pipe(r#"/len ["a","b","c"]"#), "3");
    assert_eq!(pipe(r#"/len {"a":1,"b":2}"#), "2");
    assert_eq!(pipe("/len 12345"), "5");
}

#[test]
fn sort_orders_a_list_by_value() {
    assert_eq!(pipe(r#"/sort ["c","a","b"]"#), r#"["a","b","c"]"#);
    assert_eq!(pipe("/sort [3, 1, 2]"), "[1,2,3]");
}

#[test]
fn sort_orders_a_dictionary_by_key_and_by_value_when_asked() {
    assert_eq!(pipe(r#"/sort {"b":1,"a":2}"#), r#"["a","b"]"#);
    assert_eq!(pipe(r#"/sort keysort=false {"b":1,"a":2}"#), r#"["b","a"]"#);
}

#[test]
fn sort_leaves_a_value_that_is_no_json_holder_alone() {
    assert_eq!(pipe("/sort not a list"), "not a list");
}

#[test]
fn array_wrap_makes_a_one_item_list_of_what_it_is_given() {
    assert_eq!(pipe("/array-wrap one"), r#"["one"]"#);
    assert_eq!(pipe("/list-wrap one"), r#"["one"]"#);
    assert_eq!(pipe(r#"/array-wrap ["a"]"#), r#"["a"]"#);
    assert_eq!(pipe(r#"/array-wrap {"a":1}"#), r#"[{"a":1}]"#);
}

#[test]
fn array_wrap_answers_an_empty_list_for_an_empty_value() {
    assert_eq!(pipe("/array-wrap"), "[]");
}

#[test]
fn array_wrap_keeps_a_json_primitive_as_one_when_stringify_is_off() {
    assert_eq!(pipe("/array-wrap 7"), r#"["7"]"#);
    assert_eq!(pipe("/array-wrap stringify=false 7"), "[7]");
    assert_eq!(pipe("/array-wrap stringify=false null"), "[null]");
}

#[test]
fn array_unwrap_takes_the_first_item_out_of_a_list() {
    assert_eq!(pipe(r#"/array-unwrap ["a","b"]"#), "a");
    assert_eq!(pipe(r#"/list-unwrap ["a","b"]"#), "a");
    assert_eq!(pipe("/array-unwrap []"), "");
    assert_eq!(pipe("/array-unwrap plain"), "plain");
    assert_eq!(pipe(r#"/array-unwrap [{"a":1}]"#), r#"{"a":1}"#);
}

#[test]
fn a_list_survives_a_round_trip_through_the_pipe() {
    assert_eq!(pipe("/array-wrap one | /array-unwrap"), "one");
}
