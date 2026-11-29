//! The commands over the set files and over the two set lists a script can
//! change.

use serde_json::{Value as Json, json};

use crate::{Scene, strings};

#[test]
fn qr_set_list_answers_every_set_the_folder_holds() {
    let scene = Scene::new("qr-set-list");
    scene.holding("Alpha", "One", "/setvar key=a one", json!({}));
    scene.holding("Beta", "Two", "/setvar key=b two", json!({}));

    assert_eq!(strings(&scene.pipe("/qr-set-list")), ["Alpha", "Beta"]);
}

#[test]
fn qr_set_list_answers_the_global_list_and_the_chats_own() {
    let scene = Scene::new("qr-set-list-where");
    scene.holding("Alpha", "One", "/setvar key=a one", json!({}));
    scene.holding("Beta", "Two", "/setvar key=b two", json!({}));
    scene.global(&["Alpha"]);
    scene.for_chat(&["Beta"]);

    assert_eq!(strings(&scene.pipe("/qr-set-list global")), ["Alpha"]);
    assert_eq!(strings(&scene.pipe("/qr-set-list chat")), ["Beta"]);
}

#[test]
fn qr_set_create_writes_a_set_holding_no_replies() {
    let scene = Scene::new("qr-set-create");

    scene.pipe("/qr-set-create Mine");

    let held: Json = serde_json::from_str(&scene.file("Mine")).expect("JSON");
    assert_eq!(held["name"], json!("Mine"));
    assert_eq!(held["qrList"], json!([]));
    assert_eq!(held["disableSend"], json!(false));
}

#[test]
fn qr_set_create_takes_the_three_switches_of_a_set() {
    let scene = Scene::new("qr-set-create-switches");

    scene.pipe("/qr-set-create nosend=true before=true inject=true Mine");

    let held: Json = serde_json::from_str(&scene.file("Mine")).expect("JSON");
    assert_eq!(held["disableSend"], json!(true));
    assert_eq!(held["placeBeforeInput"], json!(true));
    assert_eq!(held["injectInput"], json!(true));
}

#[test]
fn qr_set_create_takes_the_name_sillytavern_reads_over_the_unnamed_one() {
    let scene = Scene::new("qr-set-create-name");

    scene.pipe("/qr-set-create name=Named");

    assert!(scene.has("Named"));
}

#[test]
fn qr_presetadd_is_the_older_name_of_qr_set_create() {
    let scene = Scene::new("qr-presetadd");

    scene.pipe("/qr-presetadd Older");

    assert!(scene.has("Older"));
}

#[test]
fn qr_set_update_leaves_the_replies_and_turns_an_omitted_switch_off() {
    let scene = Scene::new("qr-set-update");
    scene.holding("Mine", "One", "/setvar key=a one", json!({}));
    scene.pipe("/qr-set-update nosend=true before=true Mine");

    scene.pipe("/qr-set-update nosend=true Mine");

    let held: Json = serde_json::from_str(&scene.file("Mine")).expect("JSON");
    assert_eq!(held["disableSend"], json!(true));
    assert_eq!(held["placeBeforeInput"], json!(false));
    assert_eq!(held["qrList"][0]["label"], json!("One"));
}

#[test]
fn qr_set_update_answers_nothing_for_a_set_no_file_carries() {
    let scene = Scene::new("qr-set-update-missing");

    assert_eq!(scene.pipe("/qr-set-update nosend=true Nowhere"), "");
    assert!(!scene.has("Nowhere"));
}

#[test]
fn qr_set_delete_takes_the_file_away() {
    let scene = Scene::new("qr-set-delete");
    scene.holding("Mine", "One", "/setvar key=a one", json!({}));

    scene.pipe("/qr-set-delete Mine");

    assert!(!scene.has("Mine"));
}

#[test]
fn qr_set_on_and_off_change_the_list_every_chat_shows() {
    let scene = Scene::new("qr-set-on");
    scene.holding("Mine", "One", "/setvar key=a one", json!({}));

    scene.pipe("/qr-set-on Mine");
    let (global, chat, _card) = scene.lists();
    assert_eq!(global, ["Mine"]);
    assert!(chat.is_empty());

    scene.pipe("/qr-set-off Mine");
    assert!(scene.lists().0.is_empty());
}

#[test]
fn qr_set_on_twice_leaves_one_link() {
    let scene = Scene::new("qr-set-on-twice");
    scene.holding("Mine", "One", "/setvar key=a one", json!({}));

    scene.pipe("/qr-set-on Mine");
    scene.pipe("/qr-set-on Mine");

    assert_eq!(scene.lists().0, ["Mine"]);
}

#[test]
fn qr_set_turns_a_set_on_and_then_off_again() {
    let scene = Scene::new("qr-set-toggle");
    scene.holding("Mine", "One", "/setvar key=a one", json!({}));

    scene.pipe("/qr-set Mine");
    assert_eq!(scene.lists().0, ["Mine"]);

    scene.pipe("/qr-set Mine");
    assert!(scene.lists().0.is_empty());
}

#[test]
fn qr_chat_set_on_and_off_change_the_list_this_chat_shows() {
    let scene = Scene::new("qr-chat-set");
    scene.holding("Mine", "One", "/setvar key=a one", json!({}));

    scene.pipe("/qr-chat-set-on Mine");
    let (global, chat, _card) = scene.lists();
    assert!(global.is_empty());
    assert_eq!(chat, ["Mine"]);

    scene.pipe("/qr-chat-set-off Mine");
    assert!(scene.lists().1.is_empty());
}

#[test]
fn qr_chat_set_turns_a_set_on_and_then_off_again() {
    let scene = Scene::new("qr-chat-set-toggle");
    scene.holding("Mine", "One", "/setvar key=a one", json!({}));

    scene.pipe("/qr-chat-set Mine");
    assert_eq!(scene.lists().1, ["Mine"]);

    scene.pipe("/qr-chat-set Mine");
    assert!(scene.lists().1.is_empty());
}

#[test]
fn qr_set_on_can_add_a_set_whose_buttons_stay_hidden() {
    let scene = Scene::new("qr-set-on-hidden");
    scene.holding("Mine", "One", "/setvar key=a one", json!({}));

    scene.pipe("/qr-set-on visible=false Mine");

    assert_eq!(scene.visible("Mine"), Some(false));
}

#[test]
fn a_list_leaves_out_a_set_no_file_carries() {
    let scene = Scene::new("qr-set-on-missing");

    assert_eq!(scene.pipe("/qr-set-on Nowhere"), "");
    assert!(scene.lists().0.is_empty());
}
