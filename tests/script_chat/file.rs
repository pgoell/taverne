use taverne::format::chat::Chat;

use crate::{CHAT, Scene};

#[test]
fn getchatname_answers_the_chats_file_name() {
    let mut scene = Scene::new("name");

    assert_eq!(scene.pipe("/getchatname"), CHAT);
}

#[test]
fn renamechat_renames_the_file_and_the_run_goes_on_against_the_new_name() {
    let mut scene = Scene::new("rename");

    assert_eq!(
        scene.pipe("/renamechat Tea with Ada | /getchatname"),
        "Tea with Ada"
    );

    assert_eq!(scene.chats(), ["Tea with Ada.jsonl"]);
    assert_eq!(scene.named(), "Tea with Ada");
    assert_eq!(scene.file().len(), 2);
}

#[test]
fn renamechat_without_a_name_says_so_and_renames_nothing() {
    let mut scene = Scene::new("rename-nameless");

    let ran = scene.run("/renamechat");

    assert_eq!(
        ran.said(),
        ["name must be provided as an argument to rename this chat"]
    );
    assert_eq!(ran.pipe.expect("the run goes on"), "");
    assert_eq!(scene.chats(), [format!("{CHAT}.jsonl")]);
}

#[test]
fn renamechat_onto_a_name_that_is_taken_refuses() {
    let mut scene = Scene::new("rename-taken");
    scene.pipe("/branch-create 0");
    let taken = scene
        .chats()
        .into_iter()
        .find(|name| name != &format!("{CHAT}.jsonl"))
        .expect("the branch is there");
    let taken = taken.strip_suffix(".jsonl").expect("a chat file");

    let failure = scene.failure(&format!("/renamechat {taken}"));

    assert!(
        failure.to_string().contains("already has a chat"),
        "{failure}"
    );
}

#[test]
fn forcesave_writes_the_chat_out_unchanged_and_refreshes_its_integrity() {
    let mut scene = Scene::new("forcesave");
    let before = scene.metadata()["integrity"].clone();

    scene.pipe("/forcesave");

    assert_eq!(scene.file().len(), 2);
    assert_ne!(scene.metadata()["integrity"], before);
}

#[test]
fn reroll_pick_raises_the_seed_pick_draws_on_by_one() {
    let mut scene = Scene::new("reroll");

    assert_eq!(scene.pipe("/reroll-pick"), "1");
    assert_eq!(scene.metadata()["pick_reroll_seed"], 1);
    assert_eq!(scene.pipe("/reroll-pick"), "2");
}

#[test]
fn reroll_pick_takes_the_seed_it_is_given() {
    let mut scene = Scene::new("reroll-set");

    assert_eq!(scene.pipe("/reroll-pick 7"), "7");
    assert_eq!(scene.metadata()["pick_reroll_seed"], 7);
}

#[test]
fn branch_create_copies_the_chat_up_to_a_message_and_links_it() {
    let mut scene = Scene::new("branch");

    let made = scene.pipe("/branch-create 0");

    assert_eq!(made, format!("{CHAT} - Branch #1"));
    let copy = Chat::parse(&scene.text(&made));
    assert_eq!(copy.len(), 1);
    assert_eq!(copy.message(0).expect("a message").text(), "Hello there.");
    assert_eq!(
        copy.header()
            .and_then(|header| header.metadata()?.get("main_chat")?.as_str()),
        Some(CHAT)
    );
    let branches = scene
        .file()
        .message(0)
        .expect("a message")
        .extra()
        .expect("extra")["branches"]
        .clone();
    assert_eq!(branches, serde_json::json!([made]));
}

#[test]
fn branch_create_with_no_message_branches_at_the_last_one() {
    let mut scene = Scene::new("branch-last");

    let made = scene.pipe("/branch-create");

    assert_eq!(Chat::parse(&scene.text(&made)).len(), 2);
}

#[test]
fn branch_create_at_a_message_the_chat_has_not_says_so() {
    let mut scene = Scene::new("branch-missing");

    let ran = scene.run("/branch-create 9");

    assert_eq!(ran.said(), ["invalid message ID was provided"]);
    assert_eq!(ran.pipe.expect("the run goes on"), "");
    assert_eq!(scene.chats(), [format!("{CHAT}.jsonl")]);
}

#[test]
fn checkpoint_create_takes_the_name_it_is_given_and_links_the_message() {
    let mut scene = Scene::new("checkpoint");

    let made = scene.pipe("/checkpoint-create mesId=1 Before the duel");

    assert_eq!(made, "Before the duel");
    assert_eq!(Chat::parse(&scene.text(&made)).len(), 2);
    assert_eq!(
        scene
            .file()
            .message(1)
            .expect("a message")
            .extra()
            .expect("extra")["bookmark_link"],
        "Before the duel"
    );
}

#[test]
fn checkpoint_create_with_no_name_numbers_one() {
    let mut scene = Scene::new("checkpoint-numbered");

    assert_eq!(
        scene.pipe("/checkpoint-create"),
        format!("{CHAT} - Checkpoint #1")
    );
}

#[test]
fn checkpoint_get_answers_the_checkpoint_a_message_carries() {
    let mut scene = Scene::new("checkpoint-get");

    scene.pipe("/checkpoint-create mesId=1 Before the duel");

    assert_eq!(scene.pipe("/checkpoint-get 1"), "Before the duel");
    assert_eq!(scene.pipe("/checkpoint-get 0"), "");
}

#[test]
fn checkpoint_list_names_the_messages_that_carry_one() {
    let mut scene = Scene::new("checkpoint-list");

    scene.pipe("/checkpoint-create mesId=1 Before the duel");

    assert_eq!(scene.pipe("/checkpoint-list"), "[1]");
    assert_eq!(
        scene.pipe("/checkpoint-list links=true"),
        r#"["Before the duel"]"#
    );
}

#[test]
fn checkpoint_list_of_a_chat_with_none_is_an_empty_list() {
    let mut scene = Scene::new("checkpoint-list-empty");

    assert_eq!(scene.pipe("/checkpoint-list"), "[]");
}

#[test]
fn checkpoint_parent_names_the_chat_a_copy_was_made_from() {
    let mut scene = Scene::new("checkpoint-parent");

    assert_eq!(scene.pipe("/checkpoint-parent"), "");

    let made = scene.pipe("/checkpoint-create mesId=1 Before the duel");
    let mut copy = Scene::of("checkpoint-parent-copy", &scene.text(&made));

    assert_eq!(copy.pipe("/checkpoint-parent"), CHAT);
}
