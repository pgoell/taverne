use crate::{inner, parse, unnamed};

#[test]
fn a_closure_is_an_argument_value_with_its_own_steps() {
    let script =
        parse("/if left={{lastMessage}} rule=in right=surprise {: /echo SURPISE! :}").unwrap();
    let branch = inner(&script, 0);

    assert_eq!(branch.executors.len(), 1);
    assert_eq!(branch.executors[0].name, "echo");
    assert_eq!(unnamed(branch, 0), ["SURPISE!"]);
    assert_eq!(branch.raw_text(), " /echo SURPISE! ");
}

#[test]
fn two_closures_in_one_argument_keep_the_text_between_them() {
    let script = parse("/if left=1 right=1 rule=eq {: /echo yes :} {: /echo no :}").unwrap();

    assert_eq!(
        unnamed(&script, 0),
        ["{: /echo yes :}", " ", "{: /echo no :}"]
    );
}

#[test]
fn a_closure_can_hold_a_closure() {
    let text = "/while left={{getvar::word}} {: /setvar key=word {: /do-something-and-return :}() | /echo done :}";
    let script = parse(text).unwrap();
    let loop_body = inner(&script, 0);

    assert_eq!(loop_body.executors.len(), 2);
    assert_eq!(loop_body.executors[0].name, "setvar");
    let produce = inner(loop_body, 0);
    assert!(produce.execute_now);
    assert_eq!(produce.executors[0].name, "do-something-and-return");
}

#[test]
fn a_closure_written_with_parentheses_runs_where_it_stands() {
    let script = parse("/pass {: /echo inner :}()").unwrap();
    let closure = inner(&script, 0);

    assert!(closure.execute_now);
    assert_eq!(closure.span, 6..25);
}

#[test]
fn a_closure_takes_named_arguments_of_its_own() {
    let script = parse("/pass {: a=1 b= :}").unwrap();
    let closure = inner(&script, 0);

    assert_eq!(closure.arguments.len(), 2);
    assert_eq!(closure.arguments[0].name, "a");
    assert_eq!(
        closure.arguments[0].value.as_ref().map(crate::show),
        Some("1".to_owned())
    );
    assert_eq!(closure.arguments[1].name, "b");
    assert!(closure.arguments[1].value.is_none());
    assert!(closure.executors.is_empty());
}

#[test]
fn a_closure_can_be_a_named_arguments_value() {
    let script = parse("/pass then={: /echo yes :}").unwrap();
    let value = script.executors[0].named[0].value.as_ref().unwrap();

    assert_eq!(crate::show(value), "{: /echo yes :}");
}

#[test]
fn a_closure_at_the_top_level_is_not_a_step() {
    let script = parse("{: /echo x :} | /echo y").unwrap();

    assert_eq!(script.executors.len(), 1);
    assert_eq!(unnamed(&script, 0), ["y"]);
}

#[test]
fn a_closure_ends_a_split_argument_part() {
    let script = parse("/add 1 {: /echo x :} 3").unwrap();

    assert_eq!(unnamed(&script, 0), ["1", "{: /echo x :}", "3"]);
}

#[test]
fn text_around_a_closure_keeps_the_space_facing_it() {
    let script = parse("/pass a {: /echo x :} b").unwrap();

    assert_eq!(unnamed(&script, 0), ["a ", "{: /echo x :}", " b"]);
}

#[test]
fn a_closure_past_the_split_count_is_joined_into_the_rest_as_text() {
    let script = parse("/let x {: /echo a :} tail").unwrap();

    assert_eq!(unnamed(&script, 0), ["x", "[Closure] tail"]);
}

#[test]
fn a_quoted_part_after_a_closure_loses_its_quotes_when_the_rest_is_joined() {
    let script = parse("/qr-arg {: /echo a :} \"b\" \"c\" d").unwrap();

    assert_eq!(unnamed(&script, 0), ["{: /echo a :}", "b", "c d"]);
}

#[test]
fn a_closure_end_inside_a_closure_can_be_escaped() {
    let script = parse(r"/pass {: /echo title=\:} :}").unwrap();
    let closure = inner(&script, 0);

    assert_eq!(closure.executors.len(), 1);
    assert_eq!(
        closure.executors[0].named[0]
            .value
            .as_ref()
            .map(crate::show),
        Some(":}".to_owned())
    );
}
