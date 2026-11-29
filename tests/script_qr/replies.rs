//! The commands over the quick replies of one set.

use serde_json::{Value as Json, json};

use crate::{EVERY_FIELD, Scene, field, strings};

#[test]
fn qr_list_answers_the_labels_of_the_set() {
    let scene = Scene::new("qr-list");
    scene.wrote("Every Field", EVERY_FIELD);

    let listed = scene.pipe("/qr-list \"Every Field\"");

    assert_eq!(strings(&listed), ["Launch", "Quiet"]);
}

#[test]
fn qr_list_answers_nothing_for_a_set_no_file_carries() {
    let scene = Scene::new("qr-list-missing");

    assert_eq!(scene.pipe("/qr-list Nowhere"), "");
}

#[test]
fn qr_get_answers_every_field_the_reply_carries() {
    let scene = Scene::new("qr-get");
    scene.wrote("Every Field", EVERY_FIELD);

    let held: Json = serde_json::from_str(&scene.pipe("/qr-get set=\"Every Field\" label=Launch"))
        .expect("JSON");

    assert_eq!(held["label"], json!("Launch"));
    assert_eq!(held["message"], json!("/echo Launching |"));
    assert_eq!(held["automationId"], json!("launch"));
    assert_eq!(held["executeOnChatChange"], json!(true));
    assert_eq!(held["contextList"][0]["set"], json!("Other"));
}

#[test]
fn qr_get_reads_a_reply_by_its_number() {
    let scene = Scene::new("qr-get-id");
    scene.wrote("Every Field", EVERY_FIELD);

    let held: Json =
        serde_json::from_str(&scene.pipe("/qr-get set=\"Every Field\" id=2")).expect("JSON");

    assert_eq!(held["label"], json!("Quiet"));
}

#[test]
fn qr_get_needs_a_label_or_a_number() {
    let scene = Scene::new("qr-get-neither");
    scene.wrote("Every Field", EVERY_FIELD);

    assert!(
        scene
            .failure("/qr-get set=\"Every Field\"")
            .to_string()
            .contains("needs id= or label=")
    );
}

#[test]
fn qr_get_without_a_set_refuses_the_run() {
    let scene = Scene::new("qr-get-no-set");

    assert!(
        scene
            .failure("/qr-get label=Launch")
            .to_string()
            .contains("needs set=")
    );
}

#[test]
fn qr_create_adds_a_reply_the_set_file_keeps() {
    let scene = Scene::new("qr-create");
    scene.holding("Mine", "First", "/echo one", json!({}));

    scene.pipe("/qr-create set=Mine label=Second title=Tip icon=fa-pencil /echo two");

    assert_eq!(field(&scene, "Mine", 1, "label"), json!("Second"));
    assert_eq!(field(&scene, "Mine", 1, "message"), json!("/echo two"));
    assert_eq!(field(&scene, "Mine", 1, "title"), json!("Tip"));
    assert_eq!(field(&scene, "Mine", 1, "icon"), json!("fa-pencil"));
}

#[test]
fn qr_create_takes_each_trigger_by_the_name_sillytavern_gives_it() {
    let scene = Scene::new("qr-create-triggers");
    scene.holding("Mine", "First", "/echo one", json!({}));

    scene.pipe(
        "/qr-create set=Mine label=Auto startup=true user=true bot=true load=true new=true group=true generation=true hidden=true automationId=lore /echo auto",
    );

    for (key, wanted) in [
        ("executeOnStartup", true),
        ("executeOnUser", true),
        ("executeOnAi", true),
        ("executeOnChatChange", true),
        ("executeOnNewChat", true),
        ("executeOnGroupMemberDraft", true),
        ("executeBeforeGeneration", true),
        ("isHidden", true),
    ] {
        assert_eq!(field(&scene, "Mine", 1, key), json!(wanted), "{key}");
    }
    assert_eq!(field(&scene, "Mine", 1, "automationId"), json!("lore"));
}

#[test]
fn qr_create_numbers_a_reply_past_the_ones_the_set_holds() {
    let scene = Scene::new("qr-create-id");
    scene.wrote("Every Field", EVERY_FIELD);

    scene.pipe("/qr-create set=\"Every Field\" label=Third /echo three");

    assert_eq!(field(&scene, "Every Field", 2, "id"), json!(4));
    let held: Json = serde_json::from_str(&scene.file("Every Field")).expect("JSON");
    assert_eq!(held["idIndex"], json!(4));
}

#[test]
fn qr_update_changes_the_set_sillytavern_wrote_and_nothing_else() {
    let scene = Scene::new("qr-update-round-trip");
    scene.wrote("Every Field", EVERY_FIELD);
    let before = scene.file("Every Field");

    scene.pipe("/qr-update set=\"Every Field\" label=Launch title=\"Send the launch\"");

    let after = scene.file("Every Field");
    assert_eq!(
        after,
        before.replace("Send the launch script", "Send the launch")
    );
}

#[test]
fn qr_update_renames_a_reply_and_leaves_its_flags() {
    let scene = Scene::new("qr-update-newlabel");
    scene.wrote("Every Field", EVERY_FIELD);

    scene.pipe("/qr-update set=\"Every Field\" label=Quiet newlabel=Louder");

    assert_eq!(field(&scene, "Every Field", 1, "label"), json!("Louder"));
    assert_eq!(
        field(&scene, "Every Field", 1, "message"),
        json!("/echo quiet |")
    );
    assert_eq!(field(&scene, "Every Field", 1, "isHidden"), json!(true));
}

#[test]
fn qr_update_turns_one_trigger_off_and_keeps_the_rest() {
    let scene = Scene::new("qr-update-flag");
    scene.wrote("Every Field", EVERY_FIELD);

    scene.pipe("/qr-update set=\"Every Field\" id=1 user=false");

    assert_eq!(
        field(&scene, "Every Field", 0, "executeOnUser"),
        json!(false)
    );
    assert_eq!(field(&scene, "Every Field", 0, "executeOnAi"), json!(true));
    assert_eq!(
        field(&scene, "Every Field", 0, "automationId"),
        json!("launch")
    );
}

#[test]
fn qr_delete_takes_the_reply_out_of_the_set() {
    let scene = Scene::new("qr-delete");
    scene.wrote("Every Field", EVERY_FIELD);

    scene.pipe("/qr-delete set=\"Every Field\" Launch");

    let listed = scene.pipe("/qr-list \"Every Field\"");
    assert_eq!(strings(&listed), ["Quiet"]);
}

#[test]
fn qr_delete_answers_nothing_for_a_reply_the_set_has_not() {
    let scene = Scene::new("qr-delete-missing");
    scene.wrote("Every Field", EVERY_FIELD);

    assert_eq!(scene.pipe("/qr-delete set=\"Every Field\" Nowhere"), "");
    assert_eq!(strings(&scene.pipe("/qr-list \"Every Field\"")).len(), 2);
}
