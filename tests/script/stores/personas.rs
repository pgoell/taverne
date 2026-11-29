use serde_json::{Value, json};

use super::{Folder, failure, pipe};

/// A folder whose settings already list one persona, as SillyTavern's own
/// `settings.json` lists them.
fn with_persona(label: &str) -> Folder {
    let folder = Folder::new(label);
    folder.settings(&json!({
        "user_avatar": "mara.png",
        "power_user": {
            "personas": {"mara.png": "Mara"},
            "persona_descriptions": {
                "mara.png": {
                    "description": "A stoker.",
                    "position": 0,
                    "depth": 2,
                    "role": 0,
                    "lorebook": "",
                    "title": "",
                },
            },
        },
    }));
    folder
}

#[test]
fn persona_create_writes_a_persona_and_answers_its_avatar_key() {
    let folder = Folder::new("persona-create");

    let avatar = pipe(
        &folder,
        "/persona-create name=Mara description=\"A stoker.\" title=Stoker",
    );

    assert!(
        avatar.ends_with("-Mara.png"),
        "the avatar key is the clock and the name without punctuation: {avatar}"
    );
    let settings = folder.read_settings();
    assert_eq!(settings["power_user"]["personas"][&avatar], json!("Mara"));
    let described = &settings["power_user"]["persona_descriptions"][&avatar];
    assert_eq!(described["description"], json!("A stoker."));
    assert_eq!(described["title"], json!("Stoker"));
}

#[test]
fn persona_create_writes_the_chats_persona_unless_select_is_off() {
    let folder = Folder::new("persona-create-select");

    let avatar = pipe(&folder, "/persona-create name=Mara");

    assert_eq!(
        folder.read_metadata()["persona"],
        json!(avatar),
        "select= is on by default"
    );
}

#[test]
fn persona_create_leaves_the_chat_alone_when_select_is_off() {
    let folder = Folder::new("persona-create-no-select");

    pipe(&folder, "/persona-create name=Mara select=false");

    assert_eq!(folder.read_metadata().get("persona"), None);
}

#[test]
fn persona_create_refuses_a_call_with_no_name() {
    let folder = Folder::new("persona-create-bare");

    let error = failure(&folder, "/persona-create description=nobody");

    assert!(error.to_string().contains("name="), "{error}");
}

#[test]
fn persona_update_writes_the_fields_it_was_given() {
    let folder = with_persona("persona-update");

    assert_eq!(
        pipe(
            &folder,
            "/persona-update persona=Mara description=\"An engineer.\"",
        ),
        "mara.png"
    );

    let settings = folder.read_settings();
    let described = &settings["power_user"]["persona_descriptions"]["mara.png"];
    assert_eq!(described["description"], json!("An engineer."));
    assert_eq!(
        settings["power_user"]["personas"]["mara.png"],
        json!("Mara"),
        "a field it was not given stays as it was"
    );
}

#[test]
fn persona_update_reads_a_place_by_its_name_or_its_number() {
    let folder = with_persona("persona-update-place");

    pipe(&folder, "/persona-update descriptionPosition=atDepth");
    assert_eq!(
        folder.read_settings()["power_user"]["persona_descriptions"]["mara.png"]["position"],
        json!(4)
    );

    pipe(&folder, "/persona-update descriptionPosition=2");
    assert_eq!(
        folder.read_settings()["power_user"]["persona_descriptions"]["mara.png"]["position"],
        json!(2)
    );
}

#[test]
fn persona_update_leaves_a_place_it_does_not_know_alone() {
    let folder = with_persona("persona-update-unknown-place");

    pipe(&folder, "/persona-update descriptionPosition=sideways");

    assert_eq!(
        folder.read_settings()["power_user"]["persona_descriptions"]["mara.png"]["position"],
        json!(0),
        "parsePersonaPosition answering null leaves the field as it was"
    );
}

#[test]
fn persona_update_reads_a_role_by_its_name() {
    let folder = with_persona("persona-update-role");

    pipe(&folder, "/persona-update descriptionRole=assistant");

    assert_eq!(
        folder.read_settings()["power_user"]["persona_descriptions"]["mara.png"]["role"],
        json!(2)
    );
}

#[test]
fn persona_get_answers_one_field_or_the_whole_persona() {
    let folder = with_persona("persona-get");

    assert_eq!(pipe(&folder, "/persona-get field=name"), "Mara");
    assert_eq!(pipe(&folder, "/persona-get field=description"), "A stoker.");
    assert_eq!(pipe(&folder, "/persona-get field=position"), "0");
    assert_eq!(pipe(&folder, "/persona-get field=avatar"), "mara.png");
    assert_eq!(pipe(&folder, "/persona-get field=default"), "false");

    let whole: Value = serde_json::from_str(&pipe(&folder, "/persona-data"))
        .expect("the persona comes back as JSON");
    assert_eq!(whole["avatar"], json!("mara.png"));
    assert_eq!(whole["name"], json!("Mara"));
    assert_eq!(whole["connections"], json!([]));
}

#[test]
fn persona_get_answers_nothing_for_a_persona_or_field_that_is_not_there() {
    let folder = with_persona("persona-get-missing");

    assert_eq!(pipe(&folder, "/persona-get persona=Nobody field=name"), "");
    assert_eq!(pipe(&folder, "/persona-get field=nonsense"), "");
}

#[test]
fn persona_delete_takes_the_persona_out_of_the_settings() {
    let folder = with_persona("persona-delete");

    assert_eq!(pipe(&folder, "/persona-delete persona=Mara"), "true");

    assert_eq!(
        folder.read_settings()["power_user"]["personas"].get("mara.png"),
        None
    );
    assert_eq!(pipe(&folder, "/persona-delete persona=Mara"), "false");
}

#[test]
fn persona_duplicate_copies_the_persona_under_a_fresh_avatar_key() {
    let folder = with_persona("persona-duplicate");

    let copy = pipe(&folder, "/persona-duplicate persona=Mara");

    assert!(copy.ends_with("-Mara.png"), "{copy}");
    assert_ne!(copy, "mara.png");
    let settings = folder.read_settings();
    assert_eq!(settings["power_user"]["personas"][&copy], json!("Mara"));
    assert_eq!(
        settings["power_user"]["persona_descriptions"][&copy]["description"],
        json!("A stoker."),
    );
}

#[test]
fn persona_set_writes_the_chats_persona() {
    let folder = with_persona("persona-set");

    assert_eq!(pipe(&folder, "/persona Mara"), "");

    assert_eq!(folder.read_metadata()["persona"], json!("mara.png"));
}

#[test]
fn persona_set_names_a_persona_by_its_avatar_key_too() {
    let folder = with_persona("persona-set-avatar");

    pipe(&folder, "/persona-set mode=lookup mara.png");

    assert_eq!(folder.read_metadata()["persona"], json!("mara.png"));
}

#[test]
fn persona_set_writes_nothing_for_a_name_no_persona_has() {
    let folder = with_persona("persona-set-missing");

    assert_eq!(pipe(&folder, "/persona-set mode=lookup Nobody"), "");

    assert_eq!(folder.read_metadata().get("persona"), None);
}

#[test]
fn persona_set_refuses_a_name_with_no_persona_behind_it() {
    let folder = with_persona("persona-set-temp");

    let error = failure(&folder, "/persona-set mode=temp Bob");

    assert!(error.to_string().contains("client's own state"), "{error}");
}

#[test]
fn persona_lock_reads_and_writes_the_chats_own_lock() {
    let folder = with_persona("persona-lock-chat");

    assert_eq!(pipe(&folder, "/persona-lock"), "false");
    assert_eq!(pipe(&folder, "/persona-lock on"), "true");
    assert_eq!(folder.read_metadata()["persona"], json!("mara.png"));

    assert_eq!(pipe(&folder, "/persona-lock"), "true");
    assert_eq!(pipe(&folder, "/lock off"), "false");
    assert_eq!(folder.read_metadata().get("persona"), None);
}

#[test]
fn persona_lock_toggles_the_lock() {
    let folder = with_persona("persona-lock-toggle");

    assert_eq!(pipe(&folder, "/persona-lock toggle"), "true");
    assert_eq!(pipe(&folder, "/persona-lock toggle"), "false");
}

#[test]
fn persona_lock_default_writes_the_default_persona() {
    let folder = with_persona("persona-lock-default");

    assert_eq!(pipe(&folder, "/persona-lock type=default on"), "true");
    assert_eq!(
        folder.read_settings()["power_user"]["default_persona"],
        json!("mara.png")
    );

    assert_eq!(pipe(&folder, "/persona-lock type=default off"), "false");
    assert_eq!(
        folder.read_settings()["power_user"]["default_persona"],
        json!(null),
        "the key stays where the file had it, holding null"
    );
}

#[test]
fn persona_lock_character_binds_the_persona_to_the_chats_character() {
    let folder = with_persona("persona-lock-character");

    assert_eq!(pipe(&folder, "/bind type=character on"), "true");

    assert_eq!(
        folder.read_settings()["power_user"]["persona_descriptions"]["mara.png"]["connections"],
        json!([{"type": "character", "id": "Ada.png"}]),
        "getCurrentConnectionObj names the open character"
    );
    assert_eq!(pipe(&folder, "/persona-lock type=character"), "true");

    assert_eq!(pipe(&folder, "/persona-lock type=character off"), "false");
    assert_eq!(
        folder.read_settings()["power_user"]["persona_descriptions"]["mara.png"]["connections"],
        json!([])
    );
}

#[test]
fn persona_lock_refuses_a_type_it_does_not_know() {
    let folder = with_persona("persona-lock-type");

    let error = failure(&folder, "/persona-lock type=world on");

    assert!(error.to_string().contains("lock type"), "{error}");
}

#[test]
fn persona_sync_writes_the_personas_name_onto_the_users_messages() {
    let folder = with_persona("persona-sync");
    pipe(&folder, "/persona-set mode=lookup Mara");

    assert_eq!(pipe(&folder, "/persona-sync"), "");

    let lines = folder.read_chat();
    assert_eq!(lines[2]["name"], json!("Mara"));
    assert_eq!(
        lines[2]["force_avatar"],
        json!("/thumbnail?type=persona&file=mara.png"),
        "syncUserNameToPersona writes the persona's own picture"
    );
    assert_eq!(
        lines[1]["name"],
        json!("Ada"),
        "the character's messages keep their sender"
    );
}

#[test]
fn persona_sync_writes_only_the_messages_in_the_range() {
    let folder = with_persona("persona-sync-range");
    pipe(&folder, "/persona-set mode=lookup Mara");

    pipe(&folder, "/persona-sync 0-0");

    assert_eq!(
        folder.read_chat()[2]["name"],
        json!("User"),
        "the user's message is at index 1, outside the range 0-0"
    );
}

#[test]
fn persona_sync_writes_only_the_sender_that_from_names() {
    let folder = with_persona("persona-sync-from");
    pipe(&folder, "/persona-set mode=lookup Mara");

    pipe(&folder, "/sync from=Someone");

    assert_eq!(
        folder.read_chat()[2]["name"],
        json!("User"),
        "a message whose sender is not the one named keeps it"
    );
}
