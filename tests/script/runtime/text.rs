use serde_json::{Map, json};
use taverne::prompt::macros::context::Context;
use taverne::prompt::macros::context::variables::Variables;
use taverne::prompt::regex::scripts::MAX_OUTPUT_BYTES;

use super::{failure, pipe, with};

#[test]
fn upper_and_lower_change_the_case() {
    assert_eq!(pipe("/upper Blue House"), "BLUE HOUSE");
    assert_eq!(pipe("/uppercase Blue House"), "BLUE HOUSE");
    assert_eq!(pipe("/to-upper Blue House"), "BLUE HOUSE");
    assert_eq!(pipe("/lower Blue House"), "blue house");
    assert_eq!(pipe("/lowercase Blue House"), "blue house");
    assert_eq!(pipe("/to-lower Blue House"), "blue house");
}

/// The four examples of `/substr`'s own help text.
#[test]
fn substr_slices_the_text_and_counts_a_negative_index_from_the_end() {
    let held = "/let x The morning is upon us. | ";

    assert_eq!(
        pipe(&format!("{held}/substr start=-3 {{{{var::x}}}}")),
        "us."
    );
    assert_eq!(
        pipe(&format!("{held}/substr start=-3 end=-1 {{{{var::x}}}}")),
        "us"
    );
    assert_eq!(
        pipe(&format!("{held}/substr end=-1 {{{{var::x}}}}")),
        "The morning is upon us"
    );
    assert_eq!(
        pipe(&format!("{held}/substr start=4 end=-1 {{{{var::x}}}}")),
        "morning is upon us"
    );
    assert_eq!(pipe("/substring start=4 abcdefg"), "efg");
}

#[test]
fn substr_answers_nothing_when_the_end_is_not_past_the_start() {
    assert_eq!(pipe("/substr start=4 end=2 abcdefg"), "");
    assert_eq!(pipe("/substr start=99 abcdefg"), "");
}

/// The four examples of `/replace`'s own help text.
#[test]
fn replace_takes_a_literal_pattern_and_a_regular_expression_one() {
    let held = "/let x Blue house and blue car | ";

    assert_eq!(
        pipe(&format!("{held}/replace pattern=\"blue\" {{{{var::x}}}}")),
        "Blue house and  car"
    );
    assert_eq!(
        pipe(&format!(
            "{held}/replace pattern=\"blue\" replacer=\"red\" {{{{var::x}}}}"
        )),
        "Blue house and red car"
    );
    assert_eq!(
        pipe(&format!(
            "{held}/replace mode=regex pattern=\"/blue/i\" replacer=\"red\" {{{{var::x}}}}"
        )),
        "red house and blue car"
    );
    assert_eq!(
        pipe(&format!(
            "{held}/replace mode=regex pattern=\"/blue/gi\" replacer=\"red\" {{{{var::x}}}}"
        )),
        "red house and red car"
    );
}

#[test]
fn replace_keeps_the_groups_the_replacement_names() {
    assert_eq!(
        pipe("/re mode=regex pattern=\"/(\\w+)_(\\w+)/\" replacer=\"$2 $1\" color_green"),
        "green color"
    );
}

#[test]
fn replace_refuses_an_empty_pattern_and_an_unknown_mode() {
    assert!(failure("/replace text").to_string().contains("pattern="));
    assert!(
        failure("/replace mode=sideways pattern=a text")
            .to_string()
            .contains("mode=")
    );
}

/// The three examples of `/test`'s own help text.
#[test]
fn test_answers_whether_the_pattern_matches() {
    let held = "/let x Blue house and green car | ";

    assert_eq!(
        pipe(&format!("{held}/test pattern=\"green\" {{{{var::x}}}}")),
        "true"
    );
    assert_eq!(
        pipe(&format!("{held}/test pattern=\"blue\" {{{{var::x}}}}")),
        "false"
    );
    assert_eq!(
        pipe(&format!("{held}/test pattern=\"/blue/i\" {{{{var::x}}}}")),
        "true"
    );
}

/// The five examples of `/match`'s own help text.
#[test]
fn match_answers_the_groups_of_the_matches() {
    let held = "/let x color_green green lamp color_blue | ";

    assert_eq!(
        pipe(&format!("{held}/match pattern=\"green\" {{{{var::x}}}}")),
        r#"["green"]"#
    );
    assert_eq!(
        pipe(&format!(
            "{held}/match pattern=\"color_(\\w+)\" {{{{var::x}}}}"
        )),
        r#"["color_green","green"]"#
    );
    assert_eq!(
        pipe(&format!(
            "{held}/match pattern=\"/color_(\\w+)/g\" {{{{var::x}}}}"
        )),
        r#"[["color_green","green"],["color_blue","blue"]]"#
    );
    assert_eq!(
        pipe(&format!("{held}/match pattern=\"orange\" {{{{var::x}}}}")),
        ""
    );
    assert_eq!(
        pipe(&format!(
            "{held}/match pattern=\"/orange/g\" {{{{var::x}}}}"
        )),
        "[]"
    );
}

#[test]
fn trimstart_cuts_to_the_start_of_the_first_full_sentence() {
    assert_eq!(
        pipe("/trimstart This is a sentence. And here is another sentence."),
        "And here is another sentence."
    );
    assert_eq!(pipe("/trimstart No end in sight"), "No end in sight");
}

#[test]
fn trimend_cuts_to_the_end_of_the_last_full_sentence() {
    assert_eq!(pipe("/trimend Hello, world! I am from"), "Hello, world!");
    assert_eq!(pipe("/trimend No end in sight"), "No end in sight");
}

#[test]
fn fuzzy_answers_the_item_of_the_list_that_matches_the_text() {
    assert_eq!(pipe(r#"/fuzzy list=["a","b","c"] threshold=0.4 abc"#), "a");
    assert_eq!(
        pipe(r#"/fuzzy list=["apple","banana"] mode=best bananna"#),
        "banana"
    );
    assert_eq!(pipe(r#"/fuzzy list=["apple"] threshold=0.0 zzzz"#), "");
}

#[test]
fn fuzzy_reads_a_list_a_variable_holds() {
    assert_eq!(
        pipe(r#"/let items ["tea","coffee"] | /fuzzy list=items coffee"#),
        "coffee"
    );
}

#[test]
fn a_literal_replace_that_would_grow_past_the_limit_is_refused() {
    let length = 1 << 20;
    let grown = |by: usize| {
        let mut held = Map::new();
        held.insert("big".to_owned(), json!("a".repeat(length)));
        held.insert("with".to_owned(), json!("b".repeat(by)));
        with(
            "/replace pattern=a replacer={{getvar::with}} {{getvar::big}}",
            &Context::default(),
            Variables::new(Some(&held), None),
        )
        .pipe
    };

    let most = MAX_OUTPUT_BYTES / length;
    assert_eq!(grown(most).expect("it just fits").len(), MAX_OUTPUT_BYTES);
    let refused = grown(most + 1).expect_err("it is too long");
    assert!(refused.to_string().contains("too long"), "{refused}");
}
