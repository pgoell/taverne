use serde_json::{Value, json};

use super::{CARD, CHAT, Folder, failure, pipe};

#[test]
fn char_find_answers_the_avatar_key_of_a_character_by_name() {
    let folder = Folder::new("char-find");
    folder.card("Bob");

    assert_eq!(pipe(&folder, "/char-find Bob"), "Bob.png");
    assert_eq!(pipe(&folder, "/char-find Bob.png"), "Bob.png");
    assert_eq!(
        pipe(&folder, "/char-find bob"),
        "Bob.png",
        "a name matches without regard to case, as equalsIgnoreCaseAndAccents does"
    );
    assert_eq!(pipe(&folder, "/char-find Nobody"), "");
}

#[test]
fn char_find_filters_by_tag() {
    let folder = Folder::new("char-find-tag");
    folder.card("Bob");
    assert_eq!(pipe(&folder, "/tag-add name=Bob friend"), "true");

    assert_eq!(pipe(&folder, "/char-find tag=friend Bob"), "Bob.png");
    assert_eq!(
        pipe(&folder, "/char-find tag=foe Bob"),
        "",
        "a character without every named tag is filtered out"
    );
}

#[test]
fn char_get_answers_one_field_or_the_whole_card() {
    let folder = Folder::new("char-get");

    assert_eq!(
        pipe(&folder, "/char-get field=name"),
        CARD,
        "with no char= it reads the chat's own character"
    );
    let whole: Value =
        serde_json::from_str(&pipe(&folder, "/char-get")).expect("the card comes back as JSON");
    assert_eq!(whole["avatar"], json!("Ada.png"));
    assert_eq!(whole["name"], json!("Ada"));
    assert_eq!(
        whole["talkativeness"],
        json!(0.5),
        "a field the card leaves out comes back as SillyTavern's default"
    );
    assert_eq!(whole["fav"], json!(false));
}

#[test]
fn char_get_answers_nothing_for_a_character_or_field_that_is_not_there() {
    let folder = Folder::new("char-get-missing");

    assert_eq!(pipe(&folder, "/char-get char=Nobody field=name"), "");
    assert_eq!(pipe(&folder, "/char-get field=nonsense"), "");
}

#[test]
fn char_get_joins_a_list_field_with_commas() {
    let folder = Folder::new("char-get-tags");
    assert_eq!(
        pipe(&folder, "/char-update tags=one,two"),
        "Ada.png",
        "the update answers the avatar key"
    );

    assert_eq!(pipe(&folder, "/char-get field=tags"), "one, two");
}

#[test]
fn char_create_writes_a_card_and_answers_its_avatar_key() {
    let folder = Folder::new("char-create");

    assert_eq!(
        pipe(
            &folder,
            "/char-create name=Mara description=\"A stoker.\" firstMessage=Hello",
        ),
        "Mara.png"
    );

    let card = folder.read_card("Mara");
    assert_eq!(card.name, "Mara");
    assert_eq!(card.description, "A stoker.");
    assert_eq!(card.first_mes, "Hello");
}

#[test]
fn char_create_refuses_a_call_with_no_name() {
    let folder = Folder::new("char-create-bare");

    let error = failure(&folder, "/char-create description=nobody");

    assert!(error.to_string().contains("name="), "{error}");
}

#[test]
fn char_update_writes_only_the_fields_it_was_given() {
    let folder = Folder::new("char-update");
    assert_eq!(
        pipe(&folder, "/char-update scenario=\"A long haul.\""),
        "Ada.png"
    );

    let card = folder.read_card(CARD);
    assert_eq!(card.scenario, "A long haul.");
    assert_eq!(card.name, CARD, "a field it was not given stays as it was");
}

#[test]
fn char_update_reads_each_field_as_its_own_type() {
    let folder = Folder::new("char-update-types");

    pipe(
        &folder,
        "/char-update favorite=true talkativeness=0.25 depthPromptDepth=7",
    );

    let card = folder.read_card(CARD);
    assert!(card.extensions.fav);
    assert!((card.extensions.talkativeness - 0.25).abs() < f64::EPSILON);
    assert_eq!(card.extensions.depth_prompt.depth, 7);
}

#[test]
fn char_update_leaves_a_number_field_alone_for_text_that_is_no_number() {
    let folder = Folder::new("char-update-nan");

    pipe(&folder, "/char-update talkativeness=soon");

    let card = folder.read_card(CARD);
    assert!(
        (card.extensions.talkativeness - 0.5).abs() < f64::EPSILON,
        "SillyTavern's isNaN check leaves the field as it was"
    );
}

#[test]
fn char_duplicate_copies_the_card_under_the_next_number() {
    let folder = Folder::new("char-duplicate");

    assert_eq!(pipe(&folder, "/char-duplicate"), "Ada_1.png");
    assert_eq!(pipe(&folder, "/dupe char=Ada"), "Ada_2.png");

    assert_eq!(folder.read_card("Ada_1").name, CARD);
}

#[test]
fn char_delete_drops_the_card_and_its_tags() {
    let folder = Folder::new("char-delete");
    folder.card("Bob");
    pipe(&folder, "/tag-add name=Bob friend");

    assert_eq!(pipe(&folder, "/char-delete char=Bob"), "true");

    assert_eq!(
        pipe(&folder, "/char-find Bob"),
        "",
        "the card is gone from the folder"
    );
    assert_eq!(
        folder.read_settings()["tag_map"].get("Bob.png"),
        None,
        "the tag map forgets a deleted character, as SillyTavern's delete does"
    );
}

#[test]
fn char_delete_answers_false_for_a_character_that_is_not_there() {
    let folder = Folder::new("char-delete-missing");

    assert_eq!(pipe(&folder, "/char-delete char=Nobody"), "false");
}

#[test]
fn rename_char_renames_the_chats_character_and_moves_its_tags() {
    let folder = Folder::new("rename-char");
    pipe(&folder, "/tag-add friend");

    assert_eq!(pipe(&folder, "/rename-char Ada II"), "true");

    assert_eq!(folder.read_card("Ada II").name, "Ada II");
    let settings = folder.read_settings();
    assert_eq!(
        settings["tag_map"].get("Ada.png"),
        None,
        "renameTagKey moves the tags to the new key"
    );
    assert!(settings["tag_map"]["Ada II.png"].is_array());
}

#[test]
fn rename_char_answers_false_for_the_name_it_already_has() {
    let folder = Folder::new("rename-char-same");

    assert_eq!(
        pipe(&folder, "/rename-char Ada"),
        "false",
        "SillyTavern says the name did not change"
    );
}

#[test]
fn rename_char_leaves_past_chats_alone_unless_it_is_asked() {
    let folder = Folder::new("rename-char-keep");

    pipe(&folder, "/rename-char Ada II");

    let lines = folder.read_lines("Ada II", CHAT);
    assert_eq!(
        lines[1]["name"],
        json!("Ada"),
        "silent=true, the command's own default, leaves renameChats off"
    );
}

#[test]
fn rename_char_writes_the_new_name_into_past_chats_when_asked() {
    let folder = Folder::new("rename-char-chats");

    pipe(&folder, "/rename-char chats=true Ada II");

    let lines = folder.read_lines("Ada II", CHAT);
    assert_eq!(lines[0]["character_name"], json!("Ada II"));
    assert_eq!(
        lines[1]["name"],
        json!("Ada II"),
        "renamePastChats writes the name on the character's own messages"
    );
    assert_eq!(
        lines[2]["name"],
        json!("User"),
        "the user's messages keep their sender"
    );
}

#[test]
fn rename_char_refuses_an_empty_name() {
    let folder = Folder::new("rename-char-bare");

    let error = failure(&folder, "/rename-char");

    assert!(error.to_string().contains("new name"), "{error}");
}

#[test]
fn char_find_takes_a_nickname_after_a_name_and_the_chats_own_first() {
    let folder = Folder::new("char-find-nickname");
    folder.card("Aaron");
    folder.card("Bob");
    folder.nickname("Aaron", "Bob");
    assert_eq!(pipe(&folder, "/char-find Bob"), "Bob.png");

    folder.nickname("Aaron", "Mara");
    assert_eq!(pipe(&folder, "/char-find mara"), "Aaron.png");

    folder.nickname(CARD, "Mara");
    assert_eq!(pipe(&folder, "/char-find Mara"), "Ada.png");

    folder.nickname(CARD, "Bob");
    assert_eq!(pipe(&folder, "/char-find Bob"), "Ada.png");
}

#[test]
fn rename_char_writes_the_nickname_into_past_chats() {
    let folder = Folder::new("rename-nickname");
    folder.nickname(CARD, "Mara");

    assert_eq!(
        pipe(&folder, "/rename-char chats=true The Haunted Inn"),
        "true"
    );

    assert_eq!(folder.read_card("The Haunted Inn").name, "The Haunted Inn");
    let lines = folder.read_lines("The Haunted Inn", CHAT);
    assert_eq!(lines[0]["character_name"], "Mara");
    assert_eq!(lines[1]["name"], "Mara");
    assert_eq!(lines[2]["name"], "User");
}
