use serde_json::Value as Json;
use taverne::store::characters::Characters;

use super::Fixture;

/// The URLs a `/db-list` answered.
fn urls(written: &str) -> Vec<String> {
    serde_json::from_str::<Json>(written)
        .expect("the list is JSON")
        .as_array()
        .expect("an array")
        .iter()
        .map(|held| held.as_str().unwrap_or_default().to_owned())
        .collect()
}

#[test]
fn db_add_puts_a_file_on_the_chat_shelf_and_db_get_reads_it_back() {
    let fixture = Fixture::new("db-add");

    let url = fixture.run("/db-add name=notes.txt The sword was forged in a storm.");

    assert!(url.starts_with("/user/files/"), "{url}");
    assert_eq!(urls(&fixture.run("/db-list")), [url.as_str()]);
    assert_eq!(urls(&fixture.run("/db-list source=chat")), [url.as_str()]);
    assert_eq!(fixture.run("/db-list source=global"), "[]");
    assert_eq!(
        fixture.run("/db-get notes.txt"),
        "The sword was forged in a storm."
    );
    assert_eq!(
        fixture.run(&format!("/db-get {url}")),
        "The sword was forged in a storm."
    );
}

#[test]
fn db_add_puts_a_file_on_the_shelf_the_source_names() {
    let fixture = Fixture::new("db-add-global");

    let url = fixture.run("/db-add source=global name=notes.txt A global note.");

    assert_eq!(urls(&fixture.run("/db-list source=global")), [url]);
    assert_eq!(fixture.run("/db-list source=chat"), "[]");
    let settings = fixture.settings();
    assert_eq!(
        settings
            .at(&["extension_settings", "attachments"])
            .and_then(Json::as_array)
            .map(Vec::len),
        Some(1)
    );
}

#[test]
fn db_add_puts_a_file_on_the_card_shelf_under_its_avatar() {
    let fixture = Fixture::new("db-add-character");

    fixture.run("/db-add source=character name=notes.txt A card's note.");

    let settings = fixture.settings();
    assert_eq!(
        settings
            .at(&[
                "extension_settings",
                "character_attachments",
                &format!("{}.png", super::CARD),
            ])
            .and_then(Json::as_array)
            .map(Vec::len),
        Some(1),
        "{settings:?}"
    );
}

#[test]
fn db_list_answers_the_names_when_the_field_asks_for_them() {
    let fixture = Fixture::new("db-list-names");
    fixture.run("/db-add name=notes.txt A note.");

    assert_eq!(urls(&fixture.run("/db-list field=name")), ["notes.txt"]);
}

#[test]
fn db_list_gathers_the_three_shelves_in_sillytaverns_order() {
    let fixture = Fixture::new("db-list-all");
    let global = fixture.run("/db-add source=global name=one.txt One.");
    let card = fixture.run("/db-add source=character name=two.txt Two.");
    let chat = fixture.run("/db-add source=chat name=three.txt Three.");

    assert_eq!(urls(&fixture.run("/db-list")), [global, card, chat]);
}

#[test]
fn db_update_writes_over_a_file_and_keeps_the_name_it_carried() {
    let fixture = Fixture::new("db-update");
    let first = fixture.run("/db-add name=notes.txt The old text.");

    let second = fixture.run("/db-update name=notes.txt The new text.");

    assert_ne!(second, first);
    assert_eq!(urls(&fixture.run("/db-list")), [second]);
    assert_eq!(urls(&fixture.run("/db-list field=name")), ["notes.txt"]);
    assert_eq!(fixture.run("/db-get notes.txt"), "The new text.");
}

#[test]
fn db_update_answers_nothing_for_a_file_the_shelf_does_not_hold() {
    let fixture = Fixture::new("db-update-missing");

    assert_eq!(fixture.run("/db-update name=nothing.txt Text."), "");
}

#[test]
fn db_delete_takes_the_file_off_the_shelf_and_deletes_it() {
    let fixture = Fixture::new("db-delete");
    let url = fixture.run("/db-add name=notes.txt A note.");

    assert_eq!(fixture.run("/db-delete notes.txt"), "");

    assert_eq!(fixture.run("/db-list"), "[]");
    assert_eq!(fixture.run(&format!("/db-get {url}")), "");
}

#[test]
fn db_disable_switches_a_file_off_and_db_enable_switches_it_back_on() {
    let fixture = Fixture::new("db-switch");
    let url = fixture.run("/db-add name=notes.txt A note.");

    assert_eq!(fixture.run("/db-disable notes.txt"), "");

    let off = |fixture: &Fixture| {
        fixture
            .settings()
            .at(&["extension_settings", "disabled_attachments"])
            .and_then(Json::as_array)
            .cloned()
            .unwrap_or_default()
    };
    assert_eq!(off(&fixture), [Json::String(url.clone())]);
    assert_eq!(
        urls(&fixture.run("/db-list")),
        [url],
        "a list holds it still"
    );

    assert_eq!(fixture.run("/db-enable notes.txt"), "");

    assert_eq!(off(&fixture), Vec::<Json>::new());
}

#[test]
fn db_get_answers_nothing_for_a_file_the_data_bank_does_not_hold() {
    let fixture = Fixture::new("db-get-missing");

    assert_eq!(fixture.run("/db-get nothing.txt"), "");
}

/// Each vector setting read, then set, then read again, as
/// `/vector-<name> [value]` does both.
const VECTOR_SETTINGS: [(&str, &str, &str, &str); 6] = [
    ("/vector-threshold", "0.25", "0.4", "0.4"),
    ("/vector-query", "2", "3", "3"),
    ("/vector-max-entries", "5", "7", "7"),
    ("/vector-chats-state", "false", "on", "true"),
    ("/vector-files-state", "false", "true", "true"),
    ("/vector-worldinfo-state", "false", "1", "true"),
];

#[test]
fn the_vector_settings_read_their_defaults_and_keep_what_is_set() {
    let fixture = Fixture::new("vector-settings");

    for (command, default, set, now) in VECTOR_SETTINGS {
        assert_eq!(fixture.run(command), default, "{command} starts there");
        assert_eq!(
            fixture.run(&format!("{command} {set}")),
            now,
            "{command} answers what it set"
        );
        assert_eq!(fixture.run(command), now, "{command} kept it");
    }
}

#[test]
fn a_vector_setting_leaves_a_number_it_cannot_take_alone() {
    let fixture = Fixture::new("vector-bad");
    fixture.run("/vector-threshold 0.4");

    assert_eq!(fixture.run("/vector-threshold 2"), "");
    assert_eq!(fixture.run("/vector-threshold -1"), "");
    assert_eq!(fixture.run("/vector-query 0"), "");
    assert_eq!(fixture.run("/vector-max-entries nope"), "");

    assert_eq!(fixture.run("/vector-threshold"), "0.4");
    assert_eq!(fixture.run("/vector-query"), "2");
}

#[test]
fn list_gallery_answers_the_pictures_beside_the_card() {
    let fixture = Fixture::new("gallery");

    assert_eq!(fixture.run("/list-gallery"), "[]");

    let one = fixture.picture(super::CARD, "one.png");
    let two = fixture.picture(super::CARD, "two.png");

    assert_eq!(urls(&fixture.run("/list-gallery")), [one, two]);
    assert_eq!(
        urls(&fixture.run(&format!("/list-gallery char={}", super::CARD))).len(),
        2
    );
}

#[test]
fn list_gallery_finds_the_card_by_its_nickname() {
    let fixture = Fixture::new("gallery-nickname");
    let characters = Characters::new(fixture.data());
    let mut card = characters.read(super::CARD).expect("the card").card;
    card.nickname = Some("Mara".to_owned());
    characters
        .edit(super::CARD, &card)
        .expect("the card is written");
    let one = fixture.picture(super::CARD, "one.png");

    assert_eq!(urls(&fixture.run("/list-gallery char=Mara")), [one]);
}

#[test]
fn list_gallery_refuses_a_group_it_cannot_reach() {
    let fixture = Fixture::new("gallery-group");

    let failure = fixture
        .ran("/list-gallery group=Party")
        .expect_err("a group's gallery is turned down");

    assert!(failure.to_string().contains("group="), "{failure}");
}
