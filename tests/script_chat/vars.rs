use serde_json::json;

use crate::Scene;

#[test]
fn setvar_stores_the_value_and_hands_it_on() {
    let mut scene = Scene::new("vars-set");

    assert_eq!(scene.pipe("/setvar key=mood warm"), "warm");
    assert_eq!(scene.variables()["mood"], "warm");
}

#[test]
fn setvar_takes_the_name_from_key_or_from_name() {
    let mut scene = Scene::new("vars-set-name");

    assert_eq!(scene.pipe("/setvar name=mood warm"), "warm");
    assert_eq!(scene.variables()["mood"], "warm");
}

#[test]
fn setvar_without_a_name_is_refused_as_sillytavern_refuses_it() {
    let mut scene = Scene::new("vars-set-nameless");

    let failure = scene.failure("/setvar warm");

    assert!(
        failure
            .to_string()
            .contains("variable name cannot be empty"),
        "{failure}"
    );
}

#[test]
fn getvar_reads_a_value_the_same_run_wrote() {
    let mut scene = Scene::new("vars-get");

    assert_eq!(scene.pipe("/setvar key=mood warm | /getvar mood"), "warm");
}

#[test]
fn getvar_takes_the_name_from_key_as_well() {
    let mut scene = Scene::new("vars-get-key");

    assert_eq!(
        scene.pipe("/setvar key=mood warm | /getvar key=mood"),
        "warm"
    );
}

#[test]
fn getvar_reads_a_name_no_store_holds_as_the_empty_string() {
    let mut scene = Scene::new("vars-get-missing");

    assert_eq!(scene.pipe("/getvar nothing"), "");
}

#[test]
fn a_value_that_reads_as_a_number_comes_back_as_javascript_writes_it() {
    let mut scene = Scene::new("vars-number");

    assert_eq!(scene.pipe("/setvar key=size 1.50 | /getvar size"), "1.5");
}

#[test]
fn setvar_with_an_index_writes_into_the_dictionary_the_name_holds() {
    let mut scene = Scene::new("vars-index");

    scene.pipe("/setvar key=ages index=John as=number 21");

    assert_eq!(scene.variables()["ages"], json!(r#"{"John":21}"#));
    assert_eq!(scene.pipe("/getvar index=John ages"), "21");
}

#[test]
fn setvar_with_a_number_index_starts_a_list() {
    let mut scene = Scene::new("vars-index-list");

    scene.pipe("/setvar key=picks index=1 green");

    assert_eq!(scene.variables()["picks"], json!(r#"[null,"green"]"#));
}

#[test]
fn addvar_sums_two_numbers_and_stores_the_sum_as_a_number() {
    let mut scene = Scene::new("vars-add");

    assert_eq!(
        scene.pipe("/setvar key=score 5 | /addvar key=score 10"),
        "15"
    );
    assert_eq!(scene.variables()["score"], json!(15));
}

#[test]
fn addvar_joins_two_values_that_are_no_numbers() {
    let mut scene = Scene::new("vars-add-text");

    assert_eq!(
        scene.pipe("/setvar key=mood warm | /addvar key=mood er"),
        "warmer"
    );
    assert_eq!(scene.variables()["mood"], "warmer");
}

#[test]
fn addvar_appends_to_a_name_that_holds_a_list_and_answers_the_items() {
    let mut scene = Scene::of("vars-add-list", crate::FIXTURE).holding("picks", json!(r#"["a"]"#));

    assert_eq!(scene.pipe("/addvar key=picks b"), "a,b");
    assert_eq!(scene.variables()["picks"], json!(r#"["a","b"]"#));
}

#[test]
fn incvar_and_decvar_move_a_number_by_one() {
    let mut scene = Scene::new("vars-step");

    assert_eq!(scene.pipe("/setvar key=score 5 | /incvar score"), "6");
    assert_eq!(scene.pipe("/decvar score"), "5");
    assert_eq!(scene.variables()["score"], json!(5));
}

#[test]
fn incvar_on_a_name_nobody_set_counts_from_zero() {
    let mut scene = Scene::new("vars-step-fresh");

    assert_eq!(scene.pipe("/incvar turns"), "1");
}

#[test]
fn flushvar_takes_the_name_out_of_the_store() {
    let mut scene = Scene::new("vars-flush");

    scene.pipe("/setvar key=mood warm | /flushvar mood");

    assert!(!scene.variables().contains_key("mood"));
}

#[test]
fn the_global_commands_write_the_store_every_chat_shares() {
    let mut scene = Scene::new("vars-global");

    assert_eq!(scene.pipe("/setglobalvar key=theme dark"), "dark");
    assert_eq!(scene.pipe("/getglobalvar theme"), "dark");
    assert_eq!(scene.shared()["theme"], "dark");
    assert!(
        scene.variables().is_empty(),
        "a global write must not touch the chat's own store"
    );
}

#[test]
fn the_global_commands_count_and_flush_like_the_chat_ones() {
    let mut scene = Scene::new("vars-global-step");

    assert_eq!(
        scene.pipe("/setglobalvar key=score 5 | /addglobalvar key=score 2"),
        "7"
    );
    assert_eq!(scene.pipe("/incglobalvar score"), "8");
    assert_eq!(scene.pipe("/decglobalvar score"), "7");
    scene.pipe("/flushglobalvar score");
    assert!(!scene.shared().contains_key("score"));
}

#[test]
fn a_script_and_the_macro_engine_write_the_same_store() {
    let mut scene = Scene::new("vars-shared-store");

    assert_eq!(
        scene.pipe("/setvar key=mood warm | /pass {{getvar::mood}}"),
        "warm"
    );
    assert_eq!(
        scene.pipe("/pass {{setvar::mood::cool}} | /getvar mood"),
        "cool"
    );
}

#[test]
fn listvar_names_both_stores_with_the_chat_it_belongs_to() {
    let mut scene = Scene::new("vars-list");

    let shown =
        scene.pipe("/setvar key=mood warm | /setglobalvar key=theme dark | /listvar return=pipe");

    assert_eq!(
        shown,
        format!(
            "### Local variables ({}):\nmood: warm\n\n### Global variables:\ntheme: dark",
            crate::CHAT
        )
    );
}

#[test]
fn listvar_says_so_where_a_store_holds_nothing() {
    let mut scene = Scene::new("vars-list-empty");

    let shown = scene.pipe("/listvar scope=local return=pipe");

    assert_eq!(
        shown,
        format!("### Local variables ({}):\nNo local variables", crate::CHAT)
    );
}

#[test]
fn listvar_hands_both_stores_on_as_objects() {
    let mut scene = Scene::new("vars-list-object");

    let shown =
        scene.pipe("/setvar key=mood warm | /setglobalvar key=theme dark | /listvar return=object");

    assert_eq!(
        shown,
        r#"[{"key":"mood","value":"warm","scope":"local"},{"key":"theme","value":"dark","scope":"global"}]"#
    );
}

#[test]
fn the_chat_variables_the_run_wrote_are_what_the_chat_file_is_to_hold() {
    let mut scene = Scene::new("vars-metadata");

    scene.pipe("/setvar key=mood warm | /setvar key=score 3");

    assert_eq!(
        scene.variables(),
        &json!({ "mood": "warm", "score": "3" })
            .as_object()
            .expect("an object")
            .clone()
    );
}
