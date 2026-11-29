use super::Fixture;

/// The reasoning template the tests select, whose markers frame a block.
const MARKED: &str = "Marked";

fn with_template(label: &str) -> Fixture {
    let fixture = Fixture::new(label);
    fixture.reasoning_template(MARKED, "<think>", "</think>", "\n");
    fixture
}

#[test]
fn reasoning_get_answers_the_block_the_newest_message_keeps() {
    let fixture = Fixture::new("reasoning-get");

    assert_eq!(fixture.run("/reasoning-get"), "they greeted me");
}

#[test]
fn reasoning_get_takes_a_message_by_its_place() {
    let fixture = Fixture::new("reasoning-get-at");

    assert_eq!(fixture.run("/reasoning-get 1"), "they greeted me");
    assert_eq!(fixture.run("/reasoning-get 0"), "");
}

#[test]
fn reasoning_get_answers_nothing_for_a_place_no_message_holds() {
    let fixture = Fixture::new("reasoning-get-gone");

    assert_eq!(fixture.run("/reasoning-get 9"), "");
}

#[test]
fn reasoning_set_writes_the_block_into_the_chat_file() {
    let fixture = Fixture::new("reasoning-set");

    assert_eq!(
        fixture.run("/reasoning-set they said hello"),
        "they said hello"
    );

    assert_eq!(fixture.run("/reasoning-get"), "they said hello");
    let chat = fixture.chat();
    let extra = chat
        .message(1)
        .expect("the message")
        .extra()
        .expect("its extra")
        .clone();
    assert_eq!(extra["reasoning"], "they said hello");
    assert_eq!(extra["reasoning_type"], "manual");
}

#[test]
fn reasoning_set_takes_the_message_at_names() {
    let fixture = Fixture::new("reasoning-set-at");

    fixture.run("/reasoning-set at=0 the user thought first");

    assert_eq!(fixture.run("/reasoning-get 0"), "the user thought first");
    assert_eq!(fixture.run("/reasoning-get 1"), "they greeted me");
}

#[test]
fn reasoning_parse_splits_the_block_out_of_a_text() {
    let fixture = with_template("reasoning-parse");

    let answered = fixture.run("/reasoning-parse <think>weighing it</think>so, yes");

    assert_eq!(answered, "weighing it");
}

#[test]
fn reasoning_parse_answers_the_text_without_the_block() {
    let fixture = with_template("reasoning-parse-content");

    let answered = fixture.run("/reasoning-parse return=content <think>weighing it</think>so, yes");

    assert_eq!(answered, "so, yes");
}

#[test]
fn reasoning_parse_answers_nothing_for_a_text_that_opens_no_block() {
    let fixture = with_template("reasoning-parse-none");

    assert_eq!(fixture.run("/reasoning-parse just an answer"), "");
    assert_eq!(
        fixture.run("/reasoning-parse return=content just an answer"),
        "just an answer"
    );
}

#[test]
fn reasoning_parse_refuses_a_block_that_may_start_anywhere() {
    let fixture = with_template("reasoning-parse-loose");

    let failure = fixture
        .ran("/reasoning-parse strict=off a <think>late</think> block")
        .expect_err("taverne reads a block at the start alone");

    assert!(failure.to_string().contains("strict=off"), "{failure}");
}

#[test]
fn reasoning_format_joins_a_block_and_a_text_the_way_the_template_frames_them() {
    let fixture = with_template("reasoning-format");

    let answered = fixture.run(r#"/reasoning-format reasoning="weighing it" so, yes"#);

    assert_eq!(answered, "<think>weighing it</think>\nso, yes");
}

#[test]
fn reasoning_format_answers_nothing_without_a_block() {
    let fixture = with_template("reasoning-format-empty");

    assert_eq!(fixture.run("/reasoning-format so, yes"), "");
}

#[test]
fn reasoning_template_selects_the_template_the_markers_come_from() {
    let fixture = Fixture::new("reasoning-template");
    fixture.reasoning_template(MARKED, "<think>", "</think>", "\n");
    fixture.reasoning_template("Boxed", "[[", "]]", " ");

    assert_eq!(
        fixture.run(&format!("/reasoning-template {MARKED}")),
        MARKED
    );
    assert_eq!(fixture.run("/reasoning-template"), MARKED);

    assert_eq!(fixture.run("/reasoning-preset Boxed"), "Boxed");

    assert_eq!(
        fixture.run(r#"/reasoning-format reasoning=weighing yes"#),
        "[[weighing]] yes"
    );
}
