use serde_json::json;

use super::{Folder, failure, pipe};

#[test]
fn tag_add_makes_the_tag_and_puts_it_on_the_character() {
    let folder = Folder::new("tag-add");

    assert_eq!(pipe(&folder, "/tag-add friend"), "true");

    let settings = folder.read_settings();
    let tag = &settings["tags"][0];
    assert_eq!(tag["name"], json!("friend"));
    assert_eq!(
        settings["tag_map"]["Ada.png"],
        json!([tag["id"]]),
        "the tag goes on the chat's own character when no name= names one"
    );
}

#[test]
fn tag_add_answers_false_when_the_character_carries_the_tag_already() {
    let folder = Folder::new("tag-add-twice");
    assert_eq!(pipe(&folder, "/tag-add friend"), "true");

    assert_eq!(
        pipe(&folder, "/tag-add friend"),
        "false",
        "addTagToMap answers whether the tag was not there yet"
    );
    assert_eq!(
        folder.read_settings()["tags"].as_array().map(Vec::len),
        Some(1),
        "a tag of that name is reused rather than made again"
    );
}

#[test]
fn tag_add_reuses_a_tag_whose_name_differs_only_in_case() {
    let folder = Folder::new("tag-add-case");
    folder.card("Bob");
    pipe(&folder, "/tag-add friend");

    assert_eq!(pipe(&folder, "/tag-add name=Bob FRIEND"), "true");

    assert_eq!(
        folder.read_settings()["tags"].as_array().map(Vec::len),
        Some(1),
        "getTag matches a name without regard to case"
    );
}

#[test]
fn tag_add_answers_false_for_a_character_that_is_not_there() {
    let folder = Folder::new("tag-add-missing");

    assert_eq!(pipe(&folder, "/tag-add name=Nobody friend"), "false");
}

#[test]
fn tag_add_refuses_a_call_with_no_tag_name() {
    let folder = Folder::new("tag-add-bare");

    let error = failure(&folder, "/tag-add");

    assert!(error.to_string().contains("tag name"), "{error}");
}

#[test]
fn tag_remove_takes_the_tag_off_and_says_whether_it_was_on() {
    let folder = Folder::new("tag-remove");
    pipe(&folder, "/tag-add friend");

    assert_eq!(pipe(&folder, "/tag-remove friend"), "true");
    assert_eq!(
        pipe(&folder, "/tag-remove friend"),
        "false",
        "the second call finds nothing to take off"
    );
    assert_eq!(folder.read_settings()["tag_map"]["Ada.png"], json!([]));
}

#[test]
fn tag_remove_answers_false_for_a_tag_nobody_made() {
    let folder = Folder::new("tag-remove-unknown");

    assert_eq!(pipe(&folder, "/tag-remove friend"), "false");
}

#[test]
fn tag_exists_says_whether_the_character_carries_the_tag() {
    let folder = Folder::new("tag-exists");
    folder.card("Bob");
    pipe(&folder, "/tag-add friend");

    assert_eq!(pipe(&folder, "/tag-exists friend"), "true");
    assert_eq!(
        pipe(&folder, "/tag-exists name=Bob friend"),
        "false",
        "the tag is on Ada, not on Bob"
    );
    assert_eq!(pipe(&folder, "/tag-exists stranger"), "false");
}

#[test]
fn tag_list_answers_the_tags_joined_by_commas() {
    let folder = Folder::new("tag-list");
    pipe(&folder, "/tag-add friend");
    pipe(&folder, "/tag-add stoker");

    assert_eq!(pipe(&folder, "/tag-list"), "friend, stoker");
    assert_eq!(
        pipe(&folder, "/tag-list name=Nobody"),
        "",
        "a character that is not there has no tags to list"
    );
}

#[test]
fn tag_import_brings_in_the_tags_the_card_carries() {
    let folder = Folder::new("tag-import");
    pipe(&folder, "/char-update tags=stoker,engineer");

    assert_eq!(pipe(&folder, "/tag-import mode=all"), "true");

    let settings = folder.read_settings();
    let names: Vec<&str> = settings["tags"]
        .as_array()
        .expect("the tags are a list")
        .iter()
        .filter_map(|tag| tag["name"].as_str())
        .collect();
    assert_eq!(names, ["stoker", "engineer"]);
    assert_eq!(
        settings["tag_map"]["Ada.png"].as_array().map(Vec::len),
        Some(2)
    );
}

#[test]
fn tag_import_with_existing_brings_in_only_the_tags_that_are_there() {
    let folder = Folder::new("tag-import-existing");
    pipe(&folder, "/char-update tags=stoker,engineer");
    folder.card("Bob");
    pipe(&folder, "/tag-add name=Bob stoker");

    assert_eq!(pipe(&folder, "/tag-import mode=existing"), "true");

    let settings = folder.read_settings();
    assert_eq!(
        settings["tags"].as_array().map(Vec::len),
        Some(1),
        "only the tag that was already a tag of the settings comes in"
    );
    assert_eq!(
        settings["tag_map"]["Ada.png"].as_array().map(Vec::len),
        Some(1)
    );
}

#[test]
fn tag_import_with_none_brings_in_nothing() {
    let folder = Folder::new("tag-import-none");
    pipe(&folder, "/char-update tags=stoker");

    assert_eq!(pipe(&folder, "/tag-import mode=none"), "false");

    assert_eq!(
        folder.read_settings()["tags"].as_array().map(Vec::len),
        None
    );
}

#[test]
fn tag_import_leaves_out_the_two_names_sillytavern_never_imports() {
    let folder = Folder::new("tag-import-excluded");
    pipe(&folder, "/char-update tags=ROOT,TAVERN,stoker");

    pipe(&folder, "/tag-import mode=all");

    let settings = folder.read_settings();
    let names: Vec<&str> = settings["tags"]
        .as_array()
        .expect("the tags are a list")
        .iter()
        .filter_map(|tag| tag["name"].as_str())
        .collect();
    assert_eq!(names, ["stoker"], "IMPORT_EXLCUDED_TAGS stay out");
}

#[test]
fn tag_import_follows_the_saved_setting_when_it_is_given_no_mode() {
    let folder = Folder::new("tag-import-saved");
    folder.settings(&json!({"power_user": {"tag_import_setting": 3}}));
    pipe(&folder, "/char-update tags=stoker");

    assert_eq!(
        pipe(&folder, "/tag-import"),
        "true",
        "3 is tag_import_setting.ALL"
    );
    assert_eq!(
        folder.read_settings()["tags"].as_array().map(Vec::len),
        Some(1)
    );
}

#[test]
fn tag_import_brings_in_nothing_when_the_setting_asks_the_user() {
    let folder = Folder::new("tag-import-ask");
    pipe(&folder, "/char-update tags=stoker");

    assert_eq!(
        pipe(&folder, "/tag-import mode=ask"),
        "false",
        "nobody can answer the dialog on a server, as a cancelled one imports none"
    );
    assert_eq!(
        folder.read_settings()["tags"].as_array().map(Vec::len),
        None
    );
}

#[test]
fn tag_import_refuses_a_mode_it_does_not_know() {
    let folder = Folder::new("tag-import-mode");

    let error = failure(&folder, "/tag-import mode=some");

    assert!(error.to_string().contains("tag import mode"), "{error}");
}
