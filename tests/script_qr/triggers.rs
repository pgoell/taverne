//! The eight automatic runs: what each one runs, what turns them all off, and
//! what a running quick reply holds off.

use std::time::Duration;

use serde_json::{Value as Json, json};
use taverne::extensions::script::quick_replies::triggers;
use taverne::store::chats::{Folder, Revision};

use crate::{CARD, CHAT, EVERY_FIELD, Scene, wrote};

/// A set holding one quick reply per trigger, each writing a chat variable
/// under the name of the flag that ran it.
fn one_each(scene: &Scene) {
    let replies: Vec<Json> = [
        "executeOnStartup",
        "executeOnUser",
        "executeOnAi",
        "executeOnChatChange",
        "executeOnNewChat",
        "executeBeforeGeneration",
    ]
    .into_iter()
    .enumerate()
    .map(|(at, field)| {
        json!({
            "id": at + 1,
            "label": field,
            "title": "",
            "message": format!("/setvar key={field} yes"),
            "contextList": [],
            "preventAutoExecute": false,
            "isHidden": false,
            field: true,
        })
    })
    .collect();
    let held = replies.len();
    scene.wrote(
        "Auto",
        &json!({
            "version": 2,
            "name": "Auto",
            "disableSend": false,
            "qrList": replies,
            "idIndex": held,
        })
        .to_string(),
    );
    scene.enable();
    scene.global(&["Auto"]);
}

#[test]
fn each_trigger_runs_the_replies_marked_for_it_alone() {
    let scene = Scene::new("triggers-each");
    one_each(&scene);
    let state = scene.state();

    for (field, ran) in [
        (
            "executeOnChatChange",
            scene.block(triggers::chat_changed(state, Some(CARD), CHAT)),
        ),
        (
            "executeOnUser",
            scene.block(triggers::user_message(
                state,
                Some(CARD),
                CHAT,
                &mut Revision::new(String::new()),
            )),
        ),
        (
            "executeOnAi",
            scene.block(triggers::ai_message(
                state,
                Some(CARD),
                CHAT,
                &mut Revision::new(String::new()),
            )),
        ),
        (
            "executeOnNewChat",
            scene.block(triggers::new_chat(
                state,
                Some(CARD),
                CHAT,
                &mut Revision::new(String::new()),
            )),
        ),
        (
            "executeBeforeGeneration",
            scene.block(triggers::before_generation(
                state,
                Some(CARD),
                CHAT,
                &mut Revision::new(String::new()),
            )),
        ),
        (
            "executeOnStartup",
            scene.block(triggers::startup(state, Some(CARD), CHAT)),
        ),
    ] {
        assert_eq!(ran, [format!("Auto.{field}")], "{field}");
        assert_eq!(wrote(&scene, field), Some(json!("yes")), "{field}");
    }
}

#[test]
fn a_chat_change_runs_the_reply_the_client_opening_the_chat_asks_for() {
    let scene = Scene::new("triggers-chat-change");
    scene.holding(
        "Auto",
        "Opened",
        "/setvar key=opened yes",
        json!({"executeOnChatChange": true}),
    );
    scene.enable();
    scene.global(&["Auto"]);

    let ran = scene.block(triggers::chat_changed(scene.state(), Some(CARD), CHAT));

    assert_eq!(ran, ["Auto.Opened"]);
    assert_eq!(wrote(&scene, "opened"), Some(json!("yes")));
}

#[test]
fn the_startup_run_happens_once_for_the_server() {
    let scene = Scene::new("triggers-startup-once");
    scene.holding(
        "Auto",
        "Boot",
        "/setvar key=booted yes",
        json!({"executeOnStartup": true}),
    );
    scene.enable();
    scene.global(&["Auto"]);

    let first = scene.block(triggers::startup(scene.state(), Some(CARD), CHAT));
    let again = scene.block(triggers::startup(scene.state(), Some(CARD), CHAT));

    assert_eq!(first, ["Auto.Boot"]);
    assert!(again.is_empty());
}

#[test]
fn a_trigger_runs_nothing_while_quick_replies_are_off() {
    let scene = Scene::new("triggers-off");
    scene.holding(
        "Auto",
        "Opened",
        "/setvar key=opened yes",
        json!({"executeOnChatChange": true}),
    );
    scene.global(&["Auto"]);

    let ran = scene.block(triggers::chat_changed(scene.state(), Some(CARD), CHAT));

    assert!(ran.is_empty());
    assert_eq!(wrote(&scene, "opened"), None);
}

#[test]
fn a_trigger_runs_nothing_for_a_set_no_list_has_in_play() {
    let scene = Scene::new("triggers-unlisted");
    scene.holding(
        "Auto",
        "Opened",
        "/setvar key=opened yes",
        json!({"executeOnChatChange": true}),
    );
    scene.enable();

    let ran = scene.block(triggers::chat_changed(scene.state(), Some(CARD), CHAT));

    assert!(ran.is_empty());
}

#[test]
fn a_set_the_character_alone_shows_runs_its_triggers_too() {
    let scene = Scene::new("triggers-character");
    scene.holding(
        "Auto",
        "Opened",
        "/setvar key=opened yes",
        json!({"executeOnChatChange": true}),
    );
    scene.enable();
    scene.for_character(&["Auto"]);

    let ran = scene.block(triggers::chat_changed(scene.state(), Some(CARD), CHAT));

    assert_eq!(ran, ["Auto.Opened"]);
}

#[test]
fn a_group_round_runs_the_replies_marked_for_a_member_draft() {
    let scene = Scene::new("triggers-group");
    let chat = scene.group("Crew - 2026");
    scene.holding(
        "Auto",
        "Draft",
        "/setvar key=drafted yes",
        json!({"executeOnGroupMemberDraft": true}),
    );
    scene.enable();
    scene.global(&["Auto"]);

    let ran = scene.block(triggers::group_member_draft(
        scene.state(),
        &chat,
        &mut Revision::new(String::new()),
    ));

    assert_eq!(ran, ["Auto.Draft"]);
}

#[test]
fn an_activated_world_info_entry_runs_the_reply_of_its_automation_id() {
    let scene = Scene::new("triggers-automation");
    scene.wrote("Every Field", EVERY_FIELD);
    scene.holding(
        "Lore",
        "Launch pad",
        "/setvar key=automated yes",
        json!({"automationId": "launch"}),
    );
    scene.enable();
    scene.global(&["Every Field", "Lore"]);

    let ran = scene.block(triggers::world_info(
        scene.state(),
        Some(CARD),
        CHAT,
        &["launch".to_owned()],
        &mut Revision::new(String::new()),
    ));

    assert_eq!(ran, ["Lore.Launch pad"]);
    assert_eq!(wrote(&scene, "automated"), Some(json!("yes")));
}

#[test]
fn an_automation_id_no_entry_activated_runs_nothing() {
    let scene = Scene::new("triggers-automation-other");
    scene.holding(
        "Lore",
        "Launch pad",
        "/setvar key=automated yes",
        json!({"automationId": "launch"}),
    );
    scene.enable();
    scene.global(&["Lore"]);
    let state = scene.state();

    assert!(
        scene
            .block(triggers::world_info(
                state,
                Some(CARD),
                CHAT,
                &[],
                &mut Revision::new(String::new())
            ))
            .is_empty()
    );
    assert!(
        scene
            .block(triggers::world_info(
                state,
                Some(CARD),
                CHAT,
                &["other".to_owned()],
                &mut Revision::new(String::new()),
            ))
            .is_empty()
    );
}

#[test]
fn a_quick_reply_that_prevents_them_holds_off_a_trigger_meanwhile() {
    let scene = Scene::new("triggers-prevented");
    held(&scene, true);
    let state = scene.state();

    let (slow, meanwhile) = scene.block(async {
        tokio::join!(triggers::chat_changed(state, Some(CARD), CHAT), async {
            tokio::time::sleep(Duration::from_millis(60)).await;
            triggers::user_message(state, Some(CARD), CHAT, &mut Revision::new(String::new())).await
        })
    });

    assert_eq!(slow, ["Auto.Slow"]);
    assert!(meanwhile.is_empty(), "{meanwhile:?}");
    assert_eq!(
        scene.block(triggers::user_message(
            state,
            Some(CARD),
            CHAT,
            &mut Revision::new(String::new())
        )),
        ["Auto.Quick"]
    );
}

#[test]
fn a_quick_reply_that_prevents_nothing_leaves_a_trigger_alone() {
    let scene = Scene::new("triggers-allowed");
    held(&scene, false);
    let state = scene.state();

    let (slow, meanwhile) = scene.block(async {
        tokio::join!(triggers::chat_changed(state, Some(CARD), CHAT), async {
            tokio::time::sleep(Duration::from_millis(60)).await;
            triggers::user_message(state, Some(CARD), CHAT, &mut Revision::new(String::new())).await
        })
    });

    assert_eq!(slow, ["Auto.Slow"]);
    assert_eq!(meanwhile, ["Auto.Quick"]);
}

#[test]
fn a_trigger_run_that_would_ask_a_client_reads_empty_and_goes_on() {
    let scene = Scene::new("triggers-no-client");
    scene.holding(
        "Auto",
        "Shows",
        "/listvar | /setvar key=after yes",
        json!({"executeOnChatChange": true}),
    );
    scene.enable();
    scene.global(&["Auto"]);

    let ran = scene.block(triggers::chat_changed(scene.state(), Some(CARD), CHAT));

    assert_eq!(ran, ["Auto.Shows"]);
    assert_eq!(wrote(&scene, "after"), Some(json!("yes")));
}

/// A set holding a slow chat-change reply, carrying `preventAutoExecute` or
/// not, and a quick one a user message runs.
fn held(scene: &Scene, prevent: bool) {
    scene.wrote(
        "Auto",
        &json!({
            "version": 2,
            "name": "Auto",
            "disableSend": false,
            "qrList": [
                {
                    "id": 1,
                    "label": "Slow",
                    "title": "",
                    "message": "/delay 200",
                    "contextList": [],
                    "preventAutoExecute": prevent,
                    "isHidden": false,
                    "executeOnChatChange": true,
                },
                {
                    "id": 2,
                    "label": "Quick",
                    "title": "",
                    "message": "/setvar key=later yes",
                    "contextList": [],
                    "preventAutoExecute": false,
                    "isHidden": false,
                    "executeOnUser": true,
                },
            ],
            "idIndex": 2,
        })
        .to_string(),
    );
    scene.enable();
    scene.global(&["Auto"]);
}

#[test]
fn a_trigger_that_wrote_the_chat_hands_back_the_revision_after_it() {
    let scene = Scene::new("triggers-revision");
    one_each(&scene);
    let state = scene.state();
    let before = state
        .chats()
        .open(Folder::Card(CARD), CHAT)
        .expect("the chat")
        .revision;
    let mut revision = before.clone();

    scene.block(triggers::user_message(
        state,
        Some(CARD),
        CHAT,
        &mut revision,
    ));

    let after = state
        .chats()
        .open(Folder::Card(CARD), CHAT)
        .expect("the chat")
        .revision;
    assert_ne!(before, after, "the quick reply wrote the chat");
    assert_eq!(revision, after);
}
