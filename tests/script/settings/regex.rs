use serde_json::{Value as Json, json};

use super::Fixture;

/// Two scripts under one list: one that shouts, and one that is off.
fn scripts() -> Json {
    json!([
        {
            "id": "shout",
            "scriptName": "Shout",
            "findRegex": "/hello/gi",
            "replaceString": "HELLO",
            "placement": [1, 2],
        },
        {
            "id": "hush",
            "scriptName": "Hush",
            "findRegex": "/loud/gi",
            "replaceString": "quiet",
            "placement": [1, 2],
            "disabled": true,
        },
    ])
}

#[test]
fn regex_runs_a_named_script_over_a_text() {
    let fixture = Fixture::new("regex-run");
    fixture.regex(scripts());

    assert_eq!(fixture.run("/regex name=Shout hello there"), "HELLO there");
}

#[test]
fn regex_takes_the_text_down_the_pipe() {
    let fixture = Fixture::new("regex-pipe");
    fixture.regex(scripts());

    assert_eq!(
        fixture.run("/pass hello hello | /regex name=Shout"),
        "HELLO HELLO"
    );
}

#[test]
fn regex_matches_the_script_name_without_case() {
    let fixture = Fixture::new("regex-case");
    fixture.regex(scripts());

    assert_eq!(fixture.run("/regex name=shout hello"), "HELLO");
}

#[test]
fn regex_leaves_the_text_as_it_was_for_a_script_that_is_off() {
    let fixture = Fixture::new("regex-off");
    fixture.regex(scripts());

    assert_eq!(fixture.run("/regex name=Hush very loud"), "very loud");
}

#[test]
fn regex_leaves_the_text_as_it_was_for_a_script_no_list_holds() {
    let fixture = Fixture::new("regex-unknown");
    fixture.regex(scripts());

    assert_eq!(fixture.run("/regex name=Nothing hello"), "hello");
}

#[test]
fn regex_without_a_name_is_refused() {
    let fixture = Fixture::new("regex-no-name");
    fixture.regex(scripts());

    let failure = fixture.ran("/regex hello").expect_err("no name");

    assert!(failure.to_string().contains("name="), "{failure}");
}

#[test]
fn regex_state_answers_whether_a_script_is_on() {
    let fixture = Fixture::new("regex-state");
    fixture.regex(scripts());

    assert_eq!(fixture.run("/regex-state Shout"), "true");
    assert_eq!(fixture.run("/regex-state Hush"), "false");
    assert_eq!(fixture.run("/regex-state Nothing"), "");
}

#[test]
fn regex_toggle_turns_a_script_off_so_it_stops_running() {
    let fixture = Fixture::new("regex-toggle-off");
    fixture.regex(scripts());

    assert_eq!(fixture.run("/regex-toggle Shout"), "Shout");

    assert_eq!(fixture.run("/regex-state Shout"), "false");
    assert_eq!(fixture.run("/regex name=Shout hello"), "hello");
}

#[test]
fn regex_toggle_takes_a_state_outright() {
    let fixture = Fixture::new("regex-toggle-state");
    fixture.regex(scripts());

    fixture.run("/regex-toggle state=off Shout");
    assert_eq!(fixture.run("/regex-state Shout"), "false");

    fixture.run("/regex-toggle state=on Shout");

    assert_eq!(fixture.run("/regex-state Shout"), "true");
    assert_eq!(fixture.run("/regex name=Shout hello"), "HELLO");
}

#[test]
fn regex_toggle_refuses_a_script_no_list_holds() {
    let fixture = Fixture::new("regex-toggle-unknown");
    fixture.regex(scripts());

    let failure = fixture
        .ran("/regex-toggle Nothing")
        .expect_err("no such script");

    assert!(failure.to_string().contains("no regex script"), "{failure}");
}

#[test]
fn regex_preset_selects_a_preset_and_puts_its_scripts_in_place() {
    let fixture = Fixture::new("regex-preset");
    fixture.regex(scripts());
    fixture.presets(json!([
        {"id": "terse", "name": "Terse", "global": [], "scoped": [], "preset": []},
        {
            "id": "shouty",
            "name": "Shouty",
            "isSelected": true,
            "global": [{
                "id": "whisper",
                "scriptName": "Whisper",
                "findRegex": "/LOUD/g",
                "replaceString": "soft",
                "placement": [1],
            }],
            "scoped": [],
            "preset": [],
        },
    ]));

    assert_eq!(fixture.run("/regex-preset"), "shouty");

    assert_eq!(fixture.run("/regex-preset Terse"), "terse");
    assert_eq!(fixture.run("/regex-preset"), "terse");
    assert_eq!(fixture.run("/regex-state Shout"), "");
}

#[test]
fn regex_preset_refuses_one_that_carries_a_cards_scripts() {
    let fixture = Fixture::new("regex-preset-scoped");
    fixture.presets(json!([{
        "id": "mixed",
        "name": "Mixed",
        "global": [],
        "scoped": [{"id": "one", "scriptName": "One", "findRegex": "/a/", "replaceString": "b"}],
        "preset": [],
    }]));

    let failure = fixture
        .ran("/regex-preset Mixed")
        .expect_err("a card's scripts cannot be put in place here");

    assert!(failure.to_string().contains("a card"), "{failure}");
}

#[test]
fn regex_preset_refuses_malformed_presets_and_keeps_the_scripts() {
    for presets in [
        json!([{"id": "terse", "name": "Terse"}]),
        json!([{"id": "terse", "name": "Terse", "global": {"0": {}}}]),
        json!(["oops", {"id": "terse", "name": "Terse", "global": []}]),
    ] {
        let fixture = Fixture::new("regex-preset-malformed");
        fixture.regex(scripts());
        fixture.presets(presets.clone());

        let failure = fixture.ran("/regex-preset Terse");

        assert!(failure.is_err(), "{presets}");
        assert_eq!(fixture.run("/regex-state Shout"), "true", "{presets}");
    }
}
