use super::{Fixture, LOUD, PLAIN, SLIM, TERSE};

#[test]
fn instruct_selects_the_template_the_next_prompt_is_wrapped_in() {
    let fixture = Fixture::new("instruct-selects");

    assert_eq!(fixture.run(&format!("/instruct {TERSE}")), TERSE);

    let prompt = fixture.prompt();
    assert!(prompt.contains("<<in>>"), "{prompt}");
    assert!(!prompt.contains("[IN]"), "{prompt}");
}

#[test]
fn instruct_selecting_another_template_changes_the_prompt_again() {
    let fixture = Fixture::new("instruct-again");
    fixture.run(&format!("/instruct {TERSE}"));

    fixture.run(&format!("/instruct {LOUD}"));

    let prompt = fixture.prompt();
    assert!(prompt.contains("[IN]"), "{prompt}");
    assert!(!prompt.contains("<<in>>"), "{prompt}");
}

#[test]
fn instruct_turns_instruct_mode_on_so_the_sequences_reach_the_prompt() {
    let fixture = Fixture::new("instruct-on-by-select");

    assert!(
        !fixture.prompt().contains("<<in>>"),
        "instruct mode starts off"
    );
    fixture.run(&format!("/instruct {TERSE}"));

    assert_eq!(fixture.run("/instruct-state"), "true");
    assert!(fixture.prompt().contains("<<in>>"));
}

#[test]
fn instruct_answers_the_template_in_force_and_nothing_while_it_is_off() {
    let fixture = Fixture::new("instruct-reads");
    fixture.run(&format!("/instruct {TERSE}"));

    assert_eq!(fixture.run("/instruct"), TERSE);
    fixture.run("/instruct-off");

    assert_eq!(fixture.run("/instruct"), "");
    assert_eq!(fixture.run("/instruct forceGet=on"), TERSE);
}

#[test]
fn instruct_off_takes_the_sequences_out_of_the_prompt_again() {
    let fixture = Fixture::new("instruct-off");
    fixture.run(&format!("/instruct {TERSE}"));

    fixture.run("/instruct-off");

    assert!(!fixture.prompt().contains("<<in>>"));
    assert_eq!(fixture.run("/instruct-state"), "false");
}

#[test]
fn instruct_state_sets_whether_instruct_mode_is_on() {
    let fixture = Fixture::new("instruct-state");
    fixture.run(&format!("/instruct {TERSE}"));
    fixture.run("/instruct-off");

    assert_eq!(fixture.run("/instruct-state on"), "true");

    assert!(fixture.prompt().contains("<<in>>"));
}

#[test]
fn instruct_matches_a_name_that_differs_in_case_and_answers_the_real_one() {
    let fixture = Fixture::new("instruct-case");

    assert_eq!(fixture.run("/instruct terse"), TERSE);
}

#[test]
fn instruct_answers_nothing_for_a_template_the_folder_does_not_hold() {
    let fixture = Fixture::new("instruct-missing");

    assert_eq!(fixture.run("/instruct Nothing At All"), "");
}

#[test]
fn context_selects_the_story_string_the_next_prompt_is_built_from() {
    let fixture = Fixture::new("context-selects");

    assert_eq!(fixture.run(&format!("/context {SLIM}")), SLIM);

    let prompt = fixture.prompt();
    assert!(prompt.contains("<<slim>>"), "{prompt}");
    assert!(prompt.contains("<<the card>>"), "{prompt}");
    assert_eq!(fixture.run("/context"), SLIM);
}

#[test]
fn sysprompt_selects_the_system_prompt_the_next_prompt_carries() {
    let fixture = Fixture::new("sysprompt-selects");
    fixture.run(&format!("/context {SLIM}"));

    assert_eq!(fixture.run(&format!("/sysprompt {PLAIN}")), PLAIN);

    assert!(fixture.prompt().contains("<<plain system>>"));
}

#[test]
fn sysprompt_off_takes_the_system_prompt_out_of_the_prompt() {
    let fixture = Fixture::new("sysprompt-off");
    fixture.run(&format!("/context {SLIM}"));
    fixture.run(&format!("/sysprompt {PLAIN}"));

    fixture.run("/sysprompt-off");

    assert!(!fixture.prompt().contains("<<plain system>>"));
    assert_eq!(fixture.run("/sysprompt-state"), "false");
    assert_eq!(fixture.run("/sysprompt"), "");
    assert_eq!(fixture.run("/sysprompt forceGet=on"), PLAIN);
}

#[test]
fn sysprompt_state_turns_the_system_prompt_back_on() {
    let fixture = Fixture::new("sysprompt-state");
    fixture.run(&format!("/context {SLIM}"));
    fixture.run(&format!("/sysprompt {PLAIN}"));
    fixture.run("/sysprompt-off");

    assert_eq!(fixture.run("/sysprompt-state true"), "true");

    assert!(fixture.prompt().contains("<<plain system>>"));
}

#[test]
fn start_reply_with_sets_the_text_the_reply_begins_with() {
    let fixture = Fixture::new("start-reply-with");
    fixture.run(&format!("/context {SLIM}"));

    assert_eq!(fixture.run("/start-reply-with Sure!"), "Sure!");

    assert!(fixture.prompt().ends_with("Sure!"), "{}", fixture.prompt());
    assert_eq!(fixture.run("/start-reply-with"), "Sure!");
}

#[test]
fn start_reply_with_force_empties_the_text() {
    let fixture = Fixture::new("start-reply-with-force");
    fixture.run("/start-reply-with Sure!");

    assert_eq!(fixture.run("/start-reply-with force=on"), "");

    assert_eq!(fixture.run("/start-reply-with"), "");
}

#[test]
fn stop_strings_sets_the_stopping_strings_a_request_carries() {
    let fixture = Fixture::new("stop-strings");

    let answered = fixture.run(r#"/stop-strings ["goodbye","farewell"]"#);

    assert_eq!(answered, r#"["goodbye","farewell"]"#);
    assert_eq!(fixture.run("/stop-strings"), r#"["goodbye","farewell"]"#);
}

#[test]
fn stop_strings_refuses_anything_that_is_no_json_array() {
    let fixture = Fixture::new("stop-strings-bad");

    let failure = fixture
        .ran("/stop-strings goodbye")
        .expect_err("a plain word is no list");

    assert!(failure.to_string().contains("JSON array"), "{failure}");
}

#[test]
fn stop_strings_force_empties_the_list() {
    let fixture = Fixture::new("stop-strings-force");
    fixture.run(r#"/stop-strings ["goodbye"]"#);

    assert_eq!(fixture.run("/stop-strings force=on"), "[]");
}

#[test]
fn getpromptentry_answers_whether_a_prompt_entry_is_on() {
    let fixture = Fixture::new("entry-get");
    fixture.select("Rich");

    assert_eq!(fixture.run("/getpromptentry identifier=main"), "true");
}

#[test]
fn setpromptentry_turns_an_entry_off_in_the_preset_file() {
    let fixture = Fixture::new("entry-off");
    fixture.select("Rich");

    assert_eq!(fixture.run("/setpromptentry identifier=main off"), "");

    assert_eq!(fixture.run("/getpromptentry identifier=main"), "false");
    assert_eq!(
        fixture.preset("Rich")["prompt_order"][0]["order"][0]["enabled"],
        false
    );
}

#[test]
fn setpromptentry_with_no_state_flips_the_entry() {
    let fixture = Fixture::new("entry-toggle");
    fixture.select("Rich");

    fixture.run("/setpromptentry identifier=main toggle");

    assert_eq!(fixture.run("/getpromptentry identifier=main"), "false");
    fixture.run("/setpromptentry identifier=main toggle");
    assert_eq!(fixture.run("/getpromptentry identifier=main"), "true");
}

#[test]
fn setpromptentry_finds_an_entry_by_the_name_it_shows() {
    let fixture = Fixture::new("entry-by-name");
    fixture.select("Rich");

    fixture.run(r#"/setpromptentry name="Main Prompt" off"#);

    assert_eq!(fixture.run("/getpromptentry identifier=main"), "false");
}

#[test]
fn getpromptentry_answers_a_dict_for_several_identifiers() {
    let fixture = Fixture::new("entry-dict");
    fixture.select("Rich");

    let answered = fixture.run(r#"/getpromptentry identifier=["main","main"] return=dict"#);

    assert_eq!(answered, r#"{"main":true}"#);
}

#[test]
fn getpromptentry_passes_over_an_identifier_the_preset_does_not_hold() {
    let fixture = Fixture::new("entry-unknown");
    fixture.select("Rich");

    assert_eq!(fixture.run("/getpromptentry identifier=nosuch"), "");
}

#[test]
fn prompt_post_processing_answers_none_where_the_preset_names_none() {
    let fixture = Fixture::new("ppp-none");
    fixture.select("Rich");

    assert_eq!(fixture.run("/prompt-post-processing"), "none");
}

#[test]
fn prompt_post_processing_sets_the_mode_the_request_is_built_with() {
    let fixture = Fixture::new("ppp-set");
    fixture.select("Rich");

    assert_eq!(fixture.run("/ppp single"), "single");

    assert_eq!(
        fixture.preset("Rich")["custom_prompt_post_processing"],
        "single"
    );
    assert_eq!(fixture.run("/prompt-post-processing"), "single");
}

#[test]
fn prompt_post_processing_answers_the_mode_a_preset_already_carries() {
    let fixture = Fixture::new("ppp-read");
    fixture.select("Spare");

    assert_eq!(fixture.run("/prompt-post-processing"), "merge");
}

#[test]
fn prompt_post_processing_none_clears_the_setting() {
    let fixture = Fixture::new("ppp-clear");
    fixture.select("Spare");

    assert_eq!(fixture.run("/ppp none"), "");

    assert_eq!(fixture.preset("Spare")["custom_prompt_post_processing"], "");
}

#[test]
fn prompt_post_processing_refuses_a_mode_the_server_does_not_know() {
    let fixture = Fixture::new("ppp-bad");
    fixture.select("Spare");

    let failure = fixture.ran("/ppp sideways").expect_err("no such mode");

    assert!(
        failure.to_string().contains("post-processing mode"),
        "{failure}"
    );
}
