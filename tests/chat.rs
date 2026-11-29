use serde_json::{Map, json};
use taverne::format::chat::{self, Chat, DateForm, NewMessage, Speaker, Timestamp};

const HEADER: &str = r#"{"user_name":"unused","character_name":"unused","chat_metadata":{"integrity":"abc","x-note":[1,2]}}"#;

const STORED: &str = concat!(
    r#"{"user_name":"unused","character_name":"unused","chat_metadata":{"integrity":"abc","x-note":[1,2]}}"#,
    "\n",
    r#"{"name":"Ada","is_user":false,"is_system":true,"send_date":"2026-11-28T21:50:00.000Z","mes":"Hello","x-own":1,"extra":{"api":"kobold","x-extra":true}}"#,
    "\n",
    r#"{"name":"Bo","is_user":true,"send_date":"2024-6-5 @14h 56m 50s 682ms","mes":"Hi there"}"#,
);

const SWIPED: &str = concat!(
    r#"{"user_name":"unused","character_name":"unused","chat_metadata":{"integrity":"abc"}}"#,
    "\n",
    r#"{"name":"Ada","is_user":false,"send_date":"2026-11-28T21:50:00.000Z","gen_started":"2026-11-28T21:49:00.000Z","mes":"first","x-own":1,"extra":{"api":"kobold"},"swipes":["first","second"],"swipe_id":0,"swipe_info":[{"send_date":"2026-11-28T21:50:00.000Z","gen_started":"2026-11-28T21:49:00.000Z","extra":{"api":"kobold"}},{"send_date":"2026-11-28T22:00:00.000Z","extra":{"api":"openai","x-swipe":9}}]}"#,
    "\n",
    r#"{"name":"Bo","is_user":true,"send_date":1795902600000,"mes":"Hi"}"#,
);

/// 2026-11-28T21:50:00.000Z.
const MOMENT: i64 = 1_795_902_600_000;

fn message_line(chat: &Chat, index: usize) -> String {
    chat.render().lines().nth(index + 1).unwrap().to_owned()
}

#[track_caller]
fn assert_round_trips(stored: &str) {
    assert_eq!(chat::render(&chat::parse(stored)), stored);
}

#[test]
fn a_chat_round_trips_byte_for_byte() {
    assert_round_trips(STORED);
}

#[test]
fn broken_and_empty_lines_are_dropped() {
    let lines = chat::parse("{\"mes\":\"a\"}\r\nnot json\n\nnull\n0\n{\"mes\":\"b\"}\n");
    assert_eq!(lines, vec![json!({"mes": "a"}), json!({"mes": "b"})]);
}

#[test]
fn an_empty_file_is_an_empty_chat() {
    assert!(chat::parse("").is_empty());
    assert_eq!(chat::render(&[]), "");
    let chat = Chat::parse("");
    assert!(chat.header().is_none());
    assert!(chat.is_empty());
    assert_eq!(chat.render(), "");
}

#[test]
fn a_typed_chat_that_was_not_changed_round_trips_byte_for_byte() {
    let chat = Chat::parse(STORED);
    assert_eq!(chat.len(), 2);
    for message in chat.messages() {
        let _ = (message.speaker(), message.text(), message.send_date());
    }
    assert_eq!(chat.render(), STORED);
}

#[test]
fn a_message_reads_its_speaker_text_and_hidden_flag() {
    let chat = Chat::parse(STORED);
    let first = chat.message(0).unwrap();
    assert_eq!(first.speaker(), Speaker::Character("Ada"));
    assert!(!first.speaker().is_user());
    assert_eq!(first.text(), "Hello");
    assert!(first.hidden());
    let second = chat.message(1).unwrap();
    assert_eq!(second.speaker(), Speaker::User("Bo"));
    assert_eq!(second.speaker().name(), &"Bo");
    assert!(!second.hidden());
    assert!(chat.message(2).is_none());
}

#[test]
fn unknown_keys_survive_in_the_header_in_a_message_and_in_extra() {
    let mut chat = Chat::parse(STORED);
    assert!(chat.edit(0, "Changed"));
    assert!(chat.delete(1));

    let metadata = chat.header().unwrap().metadata().unwrap();
    assert_eq!(metadata.get("x-note").unwrap(), &json!([1, 2]));
    assert_eq!(metadata.get("integrity").unwrap(), "abc");
    let extra = chat.message(0).unwrap().extra().unwrap();
    assert_eq!(extra.get("x-extra").unwrap(), &json!(true));
    assert_eq!(
        message_line(&chat, 0),
        r#"{"name":"Ada","is_user":false,"is_system":true,"send_date":"2026-11-28T21:50:00.000Z","mes":"Changed","x-own":1,"extra":{"api":"kobold","x-extra":true}}"#
    );
    assert_eq!(chat.render().lines().next().unwrap(), HEADER);
}

#[test]
fn appending_writes_the_keys_sillytavern_writes() {
    let mut chat = Chat::parse(HEADER);
    let index = chat.append(NewMessage::new(
        Speaker::User("Bo".to_owned()),
        "Hi".to_owned(),
        Timestamp::from_unix_millis(MOMENT),
    ));
    assert_eq!(index, 0);
    assert_eq!(chat.len(), 1);
    assert_eq!(
        message_line(&chat, 0),
        r#"{"name":"Bo","is_user":true,"is_system":false,"send_date":"2026-11-28T21:50:00.000Z","mes":"Hi","extra":{}}"#
    );
}

#[test]
fn appending_a_hidden_message_keeps_it_out_of_the_prompt() {
    let mut chat = Chat::parse(HEADER);
    let mut message = NewMessage::new(
        Speaker::Character("Ada".to_owned()),
        "note".to_owned(),
        Timestamp::from_unix_millis(MOMENT),
    );
    message.hidden = true;
    chat.append(message);
    assert!(chat.message(0).unwrap().hidden());
}

#[test]
fn a_group_message_names_the_member_who_spoke() {
    let mut chat = Chat::parse(HEADER);
    let mut message = NewMessage::new(
        Speaker::Character("Ada".to_owned()),
        "Tea?".to_owned(),
        Timestamp::from_unix_millis(MOMENT),
    );
    message.avatar = Some("Ada Lovelace.png".to_owned());
    chat.append(message);
    assert_eq!(chat.message(0).unwrap().avatar(), Some("Ada Lovelace.png"));
    assert!(message_line(&chat, 0).ends_with(
        r#""extra":{},"force_avatar":"/thumbnail?type=avatar&file=Ada%20Lovelace.png","original_avatar":"Ada Lovelace.png"}"#
    ));
}

#[test]
fn deleting_drops_only_that_message() {
    let mut chat = Chat::parse(STORED);
    assert!(chat.delete(0));
    assert_eq!(chat.len(), 1);
    assert_eq!(chat.message(0).unwrap().text(), "Hi there");
    assert!(!chat.delete(1));
    assert_eq!(
        chat.render(),
        format!("{}\n{}", HEADER, STORED.lines().nth(2).unwrap())
    );
}

#[test]
fn editing_a_message_without_swipes_adds_no_swipe_keys() {
    let mut chat = Chat::parse(STORED);
    assert!(chat.edit(1, "Changed"));
    assert!(!chat.edit(9, "Changed"));
    assert_eq!(chat.message(1).unwrap().text(), "Changed");
    assert_eq!(chat.message(1).unwrap().swipe_count(), 0);
    assert!(chat.message(1).unwrap().shown_swipe().is_none());
}

#[test]
fn editing_keeps_the_shown_swipe_in_step() {
    let mut chat = Chat::parse(SWIPED);
    assert!(chat.edit(0, "edited"));
    let message = chat.message(0).unwrap();
    assert_eq!(message.text(), "edited");
    assert_eq!(message.swipe(0), Some("edited"));
    assert_eq!(message.swipe(1), Some("second"));
}

#[test]
fn a_message_reads_its_swipes_and_the_one_on_show() {
    let chat = Chat::parse(SWIPED);
    let message = chat.message(0).unwrap();
    assert_eq!(message.swipe_count(), 2);
    assert_eq!(message.shown_swipe(), Some(0));
    assert_eq!(message.swipe(1), Some("second"));
    assert!(message.swipe(2).is_none());
}

#[test]
fn adding_a_swipe_keeps_swipes_and_swipe_info_in_step() {
    let mut chat = Chat::parse(SWIPED);
    let added = chat
        .add_swipe(0, "third", Timestamp::from_unix_millis(MOMENT))
        .unwrap();
    assert_eq!(added, 2);
    let message = chat.message(0).unwrap();
    assert_eq!(message.swipe_count(), 3);
    assert_eq!(message.swipe(2), Some("third"));
    assert_eq!(message.shown_swipe(), Some(0));
    assert_eq!(message.text(), "first");

    assert!(chat.pick_swipe(0, 2));
    let message = chat.message(0).unwrap();
    assert_eq!(message.text(), "third");
    assert_eq!(message.send_date().unwrap().time.unix_millis(), MOMENT);
    assert!(message.extra().unwrap().is_empty());
}

#[test]
fn a_user_message_takes_no_swipes() {
    let mut chat = Chat::parse(SWIPED);
    assert!(
        chat.add_swipe(1, "nope", Timestamp::from_unix_millis(MOMENT))
            .is_none()
    );
    assert_eq!(chat.message(1).unwrap().swipe_count(), 0);
    assert!(!chat.pick_swipe(1, 0));
}

#[test]
fn picking_a_swipe_moves_mes_and_swipe_id_and_what_hangs_off_them() {
    let mut chat = Chat::parse(SWIPED);
    assert!(chat.pick_swipe(0, 1));
    let message = chat.message(0).unwrap();
    assert_eq!(message.text(), "second");
    assert_eq!(message.shown_swipe(), Some(1));
    assert_eq!(message.extra().unwrap().get("api").unwrap(), "openai");
    assert_eq!(message.extra().unwrap().get("x-swipe").unwrap(), &json!(9));
    assert_eq!(
        message_line(&chat, 0),
        r#"{"name":"Ada","is_user":false,"send_date":"2026-11-28T22:00:00.000Z","mes":"second","x-own":1,"extra":{"api":"openai","x-swipe":9},"swipes":["first","second"],"swipe_id":1,"swipe_info":[{"send_date":"2026-11-28T21:50:00.000Z","gen_started":"2026-11-28T21:49:00.000Z","extra":{"api":"kobold"}},{"send_date":"2026-11-28T22:00:00.000Z","extra":{"api":"openai","x-swipe":9}}]}"#
    );
}

#[test]
fn picking_a_swipe_that_is_not_there_changes_nothing() {
    let mut chat = Chat::parse(SWIPED);
    assert!(!chat.pick_swipe(0, 7));
    assert!(!chat.pick_swipe(9, 0));
    assert_eq!(chat.render(), SWIPED);
}

#[test]
fn swiping_away_and_back_keeps_an_edit() {
    let mut chat = Chat::parse(SWIPED);
    assert!(chat.edit(0, "edited"));
    assert!(chat.pick_swipe(0, 1));
    assert_eq!(chat.message(0).unwrap().text(), "second");
    assert!(chat.pick_swipe(0, 0));
    assert_eq!(chat.message(0).unwrap().text(), "edited");
}

#[test]
fn a_message_that_was_never_swiped_can_be_shown_from_its_own_text() {
    let mut chat = Chat::parse(concat!(
        r#"{"chat_metadata":{}}"#,
        "\n",
        r#"{"name":"Ada","is_user":false,"send_date":1795902600000,"mes":"only"}"#
    ));
    assert!(chat.pick_swipe(0, 0));
    let message = chat.message(0).unwrap();
    assert_eq!(message.text(), "only");
    assert_eq!(message.swipe_count(), 1);
    assert_eq!(message.shown_swipe(), Some(0));
    assert_eq!(message.send_date().unwrap().time.unix_millis(), MOMENT);
}

#[test]
fn send_dates_read_in_every_form_a_file_holds() {
    let cases = [
        (r#""2026-11-28T21:50:00.000Z""#, DateForm::Iso, MOMENT),
        (r#""2026-11-28T21:50:00Z""#, DateForm::Iso, MOMENT),
        (r#""2026-11-28T21:50Z""#, DateForm::Iso, MOMENT),
        (
            r#""2024-07-12T03:31:37.123+02:00""#,
            DateForm::Iso,
            1_720_747_897_123,
        ),
        ("1795902600000", DateForm::UnixMillis, MOMENT),
        (r#""1795902600000""#, DateForm::UnixMillis, MOMENT),
        (
            r#""2024-07-12@01h31m37s123ms""#,
            DateForm::Humanized,
            1_720_747_897_123,
        ),
        (
            r#""2024-7-12@01h31m37s""#,
            DateForm::Humanized,
            1_720_747_897_000,
        ),
        (
            r#""2024-6-5 @14h 56m 50s 682ms""#,
            DateForm::Humanized,
            1_717_599_410_682,
        ),
        (r#""November 28, 2026 9:50pm""#, DateForm::Meridiem, MOMENT),
        (r#""Nov 28, 2026 9:50pm""#, DateForm::Meridiem, MOMENT),
        (
            r#""November 28, 2026 12:00am""#,
            DateForm::Meridiem,
            1_795_824_000_000,
        ),
    ];
    for (stored, form, millis) in cases {
        let chat = Chat::parse(&format!("{{}}\n{{\"mes\":\"x\",\"send_date\":{stored}}}"));
        let date = chat.message(0).unwrap().send_date().unwrap();
        assert_eq!(date.form, form, "{stored}");
        assert_eq!(date.time.unix_millis(), millis, "{stored}");
    }
}

#[test]
fn a_send_date_sillytavern_rejects_reads_as_none() {
    for stored in [
        "0",
        r#""""#,
        "null",
        "-1",
        r#""not a date""#,
        r#""2024-13-01T00:00:00Z""#,
        r#""2023-02-29T00:00:00Z""#,
        r#""2024-07-12T25:00:00Z""#,
        r#""Octember 28, 2026 9:50pm""#,
    ] {
        let chat = Chat::parse(&format!("{{}}\n{{\"mes\":\"x\",\"send_date\":{stored}}}"));
        assert!(
            chat.message(0).unwrap().send_date().is_none(),
            "{stored} should not read as a date"
        );
    }
}

#[test]
fn an_untouched_message_keeps_the_date_text_the_file_held() {
    let mut chat = Chat::parse(STORED);
    assert!(chat.edit(0, "Changed"));
    assert_eq!(
        message_line(&chat, 1),
        r#"{"name":"Bo","is_user":true,"send_date":"2024-6-5 @14h 56m 50s 682ms","mes":"Hi there"}"#
    );
    assert_eq!(
        chat.message(1)
            .unwrap()
            .send_date()
            .unwrap()
            .time
            .unix_millis(),
        1_717_599_410_682
    );
}

#[test]
fn a_timestamp_writes_the_iso_text_sillytavern_writes() {
    assert_eq!(
        Timestamp::from_unix_millis(MOMENT).to_iso(),
        "2026-11-28T21:50:00.000Z"
    );
    assert_eq!(
        Timestamp::from_unix_millis(0).to_iso(),
        "1970-01-01T00:00:00.000Z"
    );
    assert_eq!(
        Timestamp::from_unix_millis(1_720_747_897_123).to_iso(),
        "2024-07-12T01:31:37.123Z"
    );
}

const AWKWARD: &str = concat!(
    r#"{"chat_metadata":{"integrity":"a-b","note":null,"deep":{"x":[1,{"y":[]}]}},"user_name":"unused"}"#,
    "\n",
    r#"{"name":"Ä Ömer","is_user":false,"mes":"héllo 😀 \"quoted\" back\\slash\nnewline\ttab","extra":{"nested":{"keep":[null,true,-7,1000]},"token_count":120}}"#,
    "\n",
    r#"{"x-first":1,"mes":"shown","name":"Ada","swipes":["shown","other"],"swipe_id":0,"swipe_info":[{"extra":{}},{"extra":{}}],"x-last":{"deep":[1,2]}}"#,
);

#[test]
fn a_chat_of_awkward_lines_round_trips_byte_for_byte() {
    let chat = Chat::parse(AWKWARD);
    assert_eq!(chat.len(), 2);
    assert_eq!(
        chat.message(0).unwrap().speaker(),
        Speaker::Character("Ä Ömer")
    );
    assert_eq!(chat.render(), AWKWARD);
}

#[test]
fn an_operation_leaves_unknown_keys_before_a_known_one_where_they_were() {
    let mut chat = Chat::parse(AWKWARD);
    assert!(chat.pick_swipe(1, 1));
    assert_eq!(
        message_line(&chat, 1),
        r#"{"x-first":1,"mes":"other","name":"Ada","swipes":["shown","other"],"swipe_id":1,"swipe_info":[{},{"extra":{}}],"x-last":{"deep":[1,2]},"extra":{}}"#
    );
    assert!(chat.edit(1, "typed"));
    let message = chat.message(1).unwrap();
    assert_eq!(message.text(), "typed");
    assert_eq!(message.swipe(1), Some("typed"));
    assert_eq!(message.swipe(0), Some("shown"));
}

#[test]
fn a_lone_high_surrogate_escape_survives() {
    assert_round_trips("{\"mes\":\"a \\ud83d b\"}");
}

#[test]
fn a_lone_low_surrogate_escape_survives() {
    assert_round_trips("{\"mes\":\"\\udc00\"}");
}

#[test]
fn a_low_surrogate_escape_before_a_high_one_survives() {
    assert_round_trips("{\"mes\":\"\\ude00\\ud83d\"}");
}

#[test]
fn a_lone_surrogate_escape_in_a_key_survives() {
    assert_round_trips("{\"\\ud83d\":\"a\",\"mes\":\"b\"}");
}

#[test]
fn an_uppercase_lone_surrogate_escape_is_stored_in_lowercase() {
    let lines = chat::parse("{\"mes\":\"\\uD83D\"}");
    assert_eq!(chat::render(&lines), "{\"mes\":\"\\ud83d\"}");
}

#[test]
fn a_surrogate_pair_becomes_its_character() {
    let lines = chat::parse("{\"mes\":\"\\ud83d\\ude00\"}");
    assert_eq!(lines, vec![json!({"mes": "\u{1F600}"})]);
    assert_eq!(chat::render(&lines), "{\"mes\":\"\u{1F600}\"}");
}

#[test]
fn an_escaped_last_code_point_becomes_the_character() {
    let lines = chat::parse("{\"mes\":\"\\udbff\\udfff\"}");
    assert_eq!(chat::render(&lines), "{\"mes\":\"\u{10FFFF}\"}");
}

#[test]
fn an_escaped_backslash_before_a_surrogate_escape_stays_text() {
    let stored = "{\"mes\":\"\\\\ud83d\"}";
    assert_eq!(chat::parse(stored), vec![json!({"mes": "\\ud83d"})]);
    assert_round_trips(stored);
}

#[test]
fn the_last_code_point_and_private_use_characters_survive() {
    assert_round_trips("{\"mes\":\"\u{10FFFF}\u{F0000}\u{10FFFF}\u{F07FF}\"}");
    assert_round_trips("{\"mes\":\"\u{10FFFE}\u{FFFFF}\"}");
    assert_round_trips("{\"mes\":\"\u{10FFFF}\\ud83d\u{10FFFF}\"}");
}

const SURROGATE: &str = concat!(
    r#"{"chat_metadata":{"integrity":"abc"}}"#,
    "\n",
    "{\"name\":\"Ada\",\"is_user\":false,\"mes\":\"broken \\ud83d here\",\"x-own\":1,\
     \"swipes\":[\"broken \\ud83d here\",\"other \\udc00\"],\"swipe_id\":0,\
     \"swipe_info\":[{\"extra\":{}},{\"extra\":{}}]}",
    "\n",
    r#"{"name":"Bo","is_user":true,"mes":"plain"}"#,
);

#[test]
fn a_typed_chat_holding_a_lone_surrogate_round_trips_byte_for_byte() {
    let chat = Chat::parse(SURROGATE);
    assert_eq!(chat.len(), 2);
    assert_eq!(chat.message(0).unwrap().swipe_count(), 2);
    assert_eq!(chat.render(), SURROGATE);
}

#[test]
fn a_lone_surrogate_survives_a_typed_edit_of_another_message() {
    let mut chat = Chat::parse(SURROGATE);
    assert!(chat.edit(1, "changed"));
    assert_eq!(message_line(&chat, 0), SURROGATE.lines().nth(1).unwrap());
    assert_eq!(chat.message(1).unwrap().text(), "changed");
}

#[test]
fn a_lone_surrogate_survives_picking_a_swipe_that_holds_one() {
    let mut chat = Chat::parse(SURROGATE);
    assert!(chat.pick_swipe(0, 1));
    assert_eq!(
        message_line(&chat, 0),
        "{\"name\":\"Ada\",\"is_user\":false,\"mes\":\"other \\udc00\",\"x-own\":1,\
         \"swipes\":[\"broken \\ud83d here\",\"other \\udc00\"],\"swipe_id\":1,\
         \"swipe_info\":[{},{\"extra\":{}}],\"extra\":{}}"
    );
}

#[test]
fn the_header_holds_the_variables_the_macros_write() {
    let mut chat = Chat::parse(STORED);
    assert!(chat.header().unwrap().variables().is_none());

    let mut variables = Map::new();
    variables.insert("mood".to_owned(), json!("warm"));
    variables.insert("turns".to_owned(), json!(3));
    assert!(chat.set_variables(&variables));

    let kept = chat.header().unwrap().variables().unwrap();
    assert_eq!(kept.get("mood").unwrap(), "warm");
    assert_eq!(kept.get("turns").unwrap(), &json!(3));
    assert_eq!(
        chat.render().lines().next().unwrap(),
        r#"{"user_name":"unused","character_name":"unused","chat_metadata":{"integrity":"abc","x-note":[1,2],"variables":{"mood":"warm","turns":3}}}"#
    );
}

#[test]
fn a_header_without_metadata_gets_it_with_the_variables() {
    let mut chat = Chat::parse(r#"{"user_name":"unused"}"#);

    assert!(chat.set_variables(&Map::new()));

    assert_eq!(
        chat.render(),
        r#"{"user_name":"unused","chat_metadata":{"variables":{}}}"#
    );
}

#[test]
fn a_chat_with_no_header_holds_no_variables() {
    let mut chat = Chat::parse("");
    assert!(!chat.set_variables(&Map::new()));
    assert_eq!(chat.render(), "");
}
