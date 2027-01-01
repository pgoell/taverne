use serde_json::{Value as Json, json};
use taverne::format::chat::Chat;

use crate::{CARD, OTHER, Scene, spoken};

/// One message's keys, as the file holds them, without the ones that carry a
/// moment this test cannot fix.
fn line(held: &Chat, index: usize) -> Json {
    let mut fields = held
        .lines()
        .get(index)
        .cloned()
        .expect("the chat holds that message");
    let object = fields.as_object_mut().expect("a message object");
    object.shift_remove("send_date");
    undated(object.get_mut("extra"));
    if let Some(Json::Array(swipes)) = object.get_mut("swipe_info") {
        for swipe in swipes {
            let info = swipe.as_object_mut().expect("a swipe info object");
            info.shift_remove("send_date");
            undated(info.get_mut("extra"));
        }
    }
    fields
}

/// `extra` without the moment it was made, which no test can fix.
fn undated(extra: Option<&mut Json>) {
    if let Some(Json::Object(extra)) = extra {
        extra.shift_remove("gen_id");
    }
}

#[test]
fn send_adds_a_user_message_at_the_end() {
    let mut scene = Scene::new("send");

    assert_eq!(scene.pipe("/send Tea, please."), "");

    let held = scene.file();
    assert_eq!(held.len(), 3);
    assert_eq!(
        line(&held, 2),
        json!({
            "name": "User",
            "is_user": true,
            "is_system": false,
            "mes": "Tea, please.",
            "extra": { "isSmallSys": false },
        })
    );
}

#[test]
fn send_takes_the_name_it_is_given() {
    let mut scene = Scene::new("send-name");

    scene.pipe("/send name=Charles Tea, please.");

    assert_eq!(
        spoken(&scene.file()).last().expect("a message"),
        &("Charles".to_owned(), "Tea, please.".to_owned())
    );
}

#[test]
fn send_with_return_pipe_hands_the_text_on() {
    let mut scene = Scene::new("send-return");

    assert_eq!(scene.pipe("/send return=pipe Tea, please."), "Tea, please.");
}

#[test]
fn an_at_argument_inserts_the_message_where_it_names() {
    let mut scene = Scene::new("send-at");

    scene.pipe("/send at=1 Wait.");

    assert_eq!(
        spoken(&scene.file())
            .into_iter()
            .map(|(_name, text)| text)
            .collect::<Vec<_>>(),
        ["Hello there.", "Wait.", "Hello, Ada."]
    );
}

#[test]
fn a_negative_at_counts_back_from_the_end_as_a_depth_does() {
    let mut scene = Scene::new("send-depth");

    scene.pipe("/send at=-1 Wait.");

    assert_eq!(
        spoken(&scene.file())
            .into_iter()
            .map(|(_name, text)| text)
            .collect::<Vec<_>>(),
        ["Hello there.", "Wait.", "Hello, Ada."]
    );
}

#[test]
fn an_at_argument_past_the_end_appends() {
    let mut scene = Scene::new("send-past");

    scene.pipe("/send at=99 Last.");

    assert_eq!(scene.file().len(), 3);
    assert_eq!(spoken(&scene.file()).last().expect("a message").1, "Last.");
}

#[test]
fn sendas_adds_a_character_message_with_one_swipe_of_its_own() {
    let mut scene = Scene::new("sendas");

    scene.pipe("/sendas name=Chloe Hehehe.");

    let held = scene.file();
    assert_eq!(
        line(&held, 2),
        json!({
            "name": "Chloe",
            "is_user": false,
            "is_system": false,
            "mes": "Hehehe.",
            "force_avatar": "/thumbnail?type=avatar&file=Chloe.png",
            "original_avatar": "Chloe.png",
            "extra": {
                "bias": Json::Null,
                "isSmallSys": false,
                "api": "manual",
                "model": "slash command",
            },
            "swipe_id": 0,
            "swipes": ["Hehehe."],
            "swipe_info": [{
                "gen_started": Json::Null,
                "gen_finished": Json::Null,
                "extra": {
                    "bias": Json::Null,
                    "isSmallSys": false,
                    "api": "manual",
                    "model": "slash command",
                },
            }],
        })
    );
    let raw = held.lines().get(2).cloned().expect("a message");
    assert_eq!(
        raw["swipe_info"][0]["send_date"], raw["send_date"],
        "the one swipe carries the message's own date"
    );
}

#[test]
fn sendas_without_a_name_speaks_as_the_character_of_the_chat() {
    let mut scene = Scene::new("sendas-nameless");

    scene.pipe("/sendas Hehehe.");

    let held = scene.file();
    assert_eq!(spoken(&held).last().expect("a message").0, CARD);
    assert!(
        !held.message(2).expect("a message").forces_avatar(),
        "the chat's own character needs no picture forced"
    );
}

#[test]
fn sendas_under_a_name_no_card_answers_to_shows_the_default_picture() {
    let mut scene = Scene::new("sendas-stranger");

    scene.pipe("/sendas name=Nobody Hehehe.");

    let held = scene.file();
    assert_eq!(spoken(&held).last().expect("a message").0, "Nobody");
    assert_eq!(
        held.message(2).expect("a message").avatar(),
        Some("img/ai4.png")
    );
}

#[test]
fn sendas_with_an_avatar_no_card_answers_to_says_so() {
    let mut scene = Scene::new("sendas-no-avatar");

    let ran = scene.run("/sendas name=Chloe avatar=Nobody Hehehe.");

    assert_eq!(ran.said(), ["character for avatar Nobody not found"]);
    assert_eq!(ran.pipe.expect("the run goes on"), "");
    assert_eq!(scene.file().len(), 2);
}

#[test]
fn sendas_takes_the_picture_of_the_card_the_avatar_names() {
    let mut scene = Scene::new("sendas-avatar");

    scene.pipe(&format!("/sendas name=Nobody avatar={OTHER} Hehehe."));

    let held = scene.file();
    assert_eq!(spoken(&held).last().expect("a message").0, "Nobody");
    assert_eq!(
        held.message(2).expect("a message").avatar(),
        Some("Chloe.png")
    );
}

#[test]
fn sys_adds_a_narrator_message_the_prompt_still_reads() {
    let mut scene = Scene::new("sys");

    scene.pipe("/sys The sun sets in the west.");

    let held = scene.file();
    assert_eq!(
        line(&held, 2),
        json!({
            "name": "System",
            "is_user": false,
            "is_system": false,
            "mes": "The sun sets in the west.",
            "force_avatar": "img/five.png",
            "extra": {
                "type": "narrator",
                "bias": Json::Null,
                "isSmallSys": false,
                "api": "manual",
                "model": "slash command",
            },
        })
    );
}

#[test]
fn nar_is_the_same_command_as_sys() {
    let mut scene = Scene::new("nar");

    scene.pipe("/nar It rains.");

    assert_eq!(
        spoken(&scene.file()).last().expect("a message"),
        &("System".to_owned(), "It rains.".to_owned())
    );
}

#[test]
fn sysname_names_the_narrator_of_this_chat_and_sys_uses_it() {
    let mut scene = Scene::new("sysname");

    scene.pipe("/sysname Storyteller | /sys It rains.");

    assert_eq!(scene.metadata()["narrator_name"], "Storyteller");
    assert_eq!(
        spoken(&scene.file()).last().expect("a message").0,
        "Storyteller"
    );
}

#[test]
fn sysname_with_nothing_puts_the_default_name_back() {
    let mut scene = Scene::new("sysname-reset");

    scene.pipe("/sysname Storyteller | /sysname");

    assert_eq!(scene.metadata()["narrator_name"], "System");
}

#[test]
fn comment_adds_a_hidden_note_under_sillytaverns_own_name() {
    let mut scene = Scene::new("comment");

    scene.pipe("/comment Remember the tea.");

    let held = scene.file();
    assert_eq!(
        line(&held, 2),
        json!({
            "name": "Note",
            "is_user": false,
            "is_system": true,
            "mes": "Remember the tea.",
            "force_avatar": "img/quill.png",
            "extra": {
                "type": "comment",
                "isSmallSys": false,
                "api": "manual",
                "model": "slash command",
            },
        })
    );
}

#[test]
fn a_message_a_command_added_marks_the_chat_tainted() {
    let mut scene = Scene::new("tainted");

    scene.pipe("/send Tea, please.");

    assert_eq!(scene.metadata()["tainted"], true);
}

#[test]
fn messages_reads_one_message_with_its_senders_name() {
    let mut scene = Scene::new("messages-one");

    assert_eq!(scene.pipe("/messages 0"), "Ada: Hello there.");
}

#[test]
fn messages_reads_a_range_a_blank_line_apart() {
    let mut scene = Scene::new("messages-range");

    assert_eq!(
        scene.pipe("/messages 0-1"),
        "Ada: Hello there.\n\nUser: Hello, Ada."
    );
}

#[test]
fn messages_leaves_the_names_out_when_asked() {
    let mut scene = Scene::new("messages-no-names");

    assert_eq!(
        scene.pipe("/messages names=off 0-1"),
        "Hello there.\n\nHello, Ada."
    );
}

#[test]
fn messages_leaves_a_hidden_message_out_until_hidden_is_on() {
    let mut scene = Scene::new("messages-hidden");

    scene.pipe("/hide 0");

    assert_eq!(scene.pipe("/messages 0-1"), "User: Hello, Ada.");
    assert_eq!(
        scene.pipe("/messages hidden=on 0-1"),
        "Ada: Hello there.\n\nUser: Hello, Ada."
    );
}

#[test]
fn messages_filters_by_role() {
    let mut scene = Scene::new("messages-role");

    scene.pipe("/sys It rains.");

    assert_eq!(scene.pipe("/messages role=user 0-2"), "User: Hello, Ada.");
    assert_eq!(
        scene.pipe("/messages role=assistant 0-2"),
        "Ada: Hello there."
    );
    assert_eq!(scene.pipe("/messages role=system 0-2"), "System: It rains.");
}

#[test]
fn messages_refuses_a_role_that_is_none_of_the_three() {
    let mut scene = Scene::new("messages-bad-role");

    let failure = scene.failure("/messages role=narrator 0");

    assert!(failure.to_string().contains("invalid role"), "{failure}");
}

#[test]
fn messages_outside_the_chat_says_the_range_is_no_range() {
    let mut scene = Scene::new("messages-out-of-range");

    let ran = scene.run("/messages 5");

    assert_eq!(ran.said(), ["invalid range: 5"]);
    assert_eq!(ran.pipe.expect("the run goes on"), "");
}

#[test]
fn hide_keeps_a_range_of_messages_out_of_the_prompt() {
    let mut scene = Scene::new("hide-range");

    scene.pipe("/hide 0-1");

    let held = scene.file();
    assert!(held.message(0).expect("a message").hidden());
    assert!(held.message(1).expect("a message").hidden());
}

#[test]
fn hide_with_no_argument_hides_the_last_message_alone() {
    let mut scene = Scene::new("hide-last");

    scene.pipe("/hide");

    let held = scene.file();
    assert!(!held.message(0).expect("a message").hidden());
    assert!(held.message(1).expect("a message").hidden());
}

#[test]
fn hide_with_a_name_hides_only_what_that_name_sent() {
    let mut scene = Scene::new("hide-name");

    scene.pipe("/hide name=User 0-1");

    let held = scene.file();
    assert!(!held.message(0).expect("a message").hidden());
    assert!(held.message(1).expect("a message").hidden());
}

#[test]
fn unhide_puts_a_hidden_message_back_in() {
    let mut scene = Scene::new("unhide");

    scene.pipe("/hide 0-1 | /unhide 0");

    let held = scene.file();
    assert!(!held.message(0).expect("a message").hidden());
    assert!(held.message(1).expect("a message").hidden());
}

#[test]
fn cut_deletes_a_message_and_answers_its_text() {
    let mut scene = Scene::new("cut-one");

    assert_eq!(scene.pipe("/cut 0"), "Hello there.\n");

    let held = scene.file();
    assert_eq!(held.len(), 1);
    assert_eq!(held.message(0).expect("a message").text(), "Hello, Ada.");
}

#[test]
fn cut_deletes_a_whole_range_and_answers_each_text_on_its_own_line() {
    let mut scene = Scene::new("cut-range");

    assert_eq!(scene.pipe("/cut 0-1"), "Hello there.\nHello, Ada.\n");
    assert!(scene.file().is_empty());
}

#[test]
fn cut_outside_the_chat_says_so_and_deletes_nothing() {
    let mut scene = Scene::new("cut-out-of-range");

    let ran = scene.run("/cut 9");

    assert_eq!(ran.pipe.expect("the run goes on"), "");
    assert_eq!(scene.file().len(), 2);
}

#[test]
fn an_index_is_resolved_against_the_chat_as_the_step_finds_it() {
    let mut scene = Scene::new("indices-move");

    scene.pipe("/cut 0 | /hide 0");

    let held = scene.file();
    assert_eq!(held.len(), 1);
    assert!(
        held.message(0).expect("a message").hidden(),
        "the hide must land on what moved up into place 0"
    );
}

#[test]
fn delname_deletes_every_message_a_name_sent() {
    let mut scene = Scene::new("delname");

    scene.pipe("/send Tea, please. | /delname User");

    assert_eq!(
        spoken(&scene.file()),
        [("Ada".to_owned(), "Hello there.".to_owned())]
    );
}

#[test]
fn delname_without_a_name_says_so_and_deletes_nothing() {
    let mut scene = Scene::new("delname-nameless");

    let ran = scene.run("/delname");

    assert_eq!(ran.pipe.expect("the run goes on"), "");
    assert_eq!(scene.file().len(), 2);
}

#[test]
fn message_role_reads_the_role_of_the_last_message() {
    let mut scene = Scene::new("role-read");

    assert_eq!(scene.pipe("/message-role"), "user");
    assert_eq!(scene.pipe("/message-role at=0"), "assistant");
}

#[test]
fn message_role_reads_a_narrator_message_as_system() {
    let mut scene = Scene::new("role-narrator");

    scene.pipe("/sys It rains.");

    assert_eq!(scene.pipe("/message-role"), "system");
}

#[test]
fn message_role_sets_the_role_it_is_given() {
    let mut scene = Scene::new("role-set");

    assert_eq!(scene.pipe("/message-role at=0 system"), "system");

    let held = scene.file();
    assert_eq!(
        held.message(0).expect("a message").extra().expect("extra")["type"],
        "narrator"
    );
    assert_eq!(scene.pipe("/message-role at=0 assistant"), "assistant");
    assert!(
        !scene
            .file()
            .message(0)
            .expect("a message")
            .extra()
            .expect("extra")
            .contains_key("type")
    );
}

#[test]
fn message_role_at_a_place_the_chat_has_not_says_so() {
    let mut scene = Scene::new("role-missing");

    let ran = scene.run("/message-role at=9 user");

    assert_eq!(ran.said(), ["no message found at the specified index"]);
    assert_eq!(ran.pipe.expect("the run goes on"), "");
}

#[test]
fn message_name_reads_and_sets_the_name_a_message_was_sent_under() {
    let mut scene = Scene::new("name-set");

    assert_eq!(scene.pipe("/message-name"), "User");
    assert_eq!(scene.pipe("/message-name at=0 Chloe"), "Chloe");

    let held = scene.file();
    assert_eq!(
        spoken(&held).first().expect("a message").0,
        "Chloe".to_owned()
    );
    assert_eq!(
        held.message(0).expect("a message").avatar(),
        Some("Chloe.png")
    );
}

#[test]
fn message_name_on_a_user_message_looks_the_name_up_among_the_personas() {
    let mut scene = Scene::new("name-persona");

    assert_eq!(scene.pipe("/message-name at=1 Charles"), "Charles");

    let held = scene.file();
    assert_eq!(spoken(&held).last().expect("a message").0, "Charles");
    assert_eq!(
        held.message(1).expect("a message").avatar(),
        Some("img/ai4.png"),
        "a name no persona answers to takes SillyTavern's default picture"
    );
}

#[test]
fn sendas_by_a_nickname_keeps_the_picture_of_the_card_that_has_it() {
    let mut scene = Scene::new("sendas-nickname");
    scene.nickname(OTHER, "Mara");

    scene.pipe("/sendas name=mara By nickname.");
    scene.pipe(&format!("/sendas name={OTHER} By card name."));

    let held = scene.file();
    for index in [2, 3] {
        let message = held.message(index).expect("a message");
        assert_eq!(message.speaker().name(), &"Mara");
        assert_eq!(message.avatar(), Some("Chloe.png"));
    }
}

#[test]
fn sendas_by_a_shared_nickname_speaks_as_the_chats_own_character() {
    let mut scene = Scene::new("sendas-shared-nickname");
    scene.nickname("Aaron", "Mara");
    scene.nickname(CARD, "Mara");

    scene.pipe("/sendas name=Mara Hehehe.");

    let held = scene.file();
    let message = held.message(2).expect("a message");
    assert_eq!(message.speaker().name(), &"Mara");
    assert!(!message.forces_avatar(), "Aaron's picture was forced");
}

#[test]
fn sendas_as_char_is_the_chats_own_character_beside_a_card_of_that_name() {
    let mut scene = Scene::new("sendas-own-first");
    scene.nickname(CARD, OTHER);

    scene.pipe("/sendas name={{char}} Hehehe.");

    let held = scene.file();
    let message = held.message(2).expect("a message");
    assert_eq!(message.speaker().name(), &OTHER);
    assert!(
        !message.forces_avatar(),
        "the other card's picture was forced"
    );
}

#[test]
fn sendas_takes_a_card_name_before_a_nickname() {
    let mut scene = Scene::new("sendas-name-first");
    scene.nickname("Aaron", OTHER);

    scene.pipe(&format!("/sendas name={OTHER} Hehehe."));

    let held = scene.file();
    let message = held.message(2).expect("a message");
    assert_eq!(message.avatar(), Some("Chloe.png"));
}

/// The first line of a chat file is its header, so a message written into a
/// file with none would be lost as one.
#[test]
fn a_message_sent_into_an_empty_chat_goes_below_a_header() {
    for command in ["send", "sendas name=Ada", "sys", "comment"] {
        let mut scene = Scene::of("send-empty", "");

        scene.pipe(&format!("/{command} First. | /{command} Second."));

        let held = scene.file();
        let header = held.header().expect("a header");
        let metadata = header.metadata().expect("the chat's metadata");
        assert_eq!(metadata["tainted"], json!(true), "{command}");
        assert!(metadata["integrity"].is_string(), "{command}");
        let texts: Vec<&str> = held.messages().map(|message| message.text()).collect();
        assert_eq!(texts, ["First.", "Second."], "{command}");
    }
}
