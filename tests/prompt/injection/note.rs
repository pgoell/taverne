use serde_json::{Map, Value, json};
use taverne::format::chat::{Chat, Header, parse, render};
use taverne::prompt::injection::note::{CharaNote, CharaPlace, Note};
use taverne::prompt::injection::prompts::Place;
use taverne::store::settings::file::Settings;
use taverne::store::settings::personas::Role;

/// A `settings.json` holding `extension_settings.note` and nothing else.
fn settings(note: Value) -> Settings {
    Settings::parse(&json!({ "extension_settings": { "note": note } }).to_string())
        .expect("the settings parse")
}

fn metadata(fields: Value) -> Map<String, Value> {
    fields.as_object().expect("an object").clone()
}

#[test]
fn the_chats_own_keys_win_over_the_users_defaults() {
    let note = Note::read(
        Some(&metadata(json!({
            "note_prompt": "Stay in the hall.",
            "note_interval": 3,
            "note_position": 2,
            "note_depth": 7,
            "note_role": 1,
        }))),
        &settings(json!({
            "default": "Stay outside.",
            "defaultInterval": 5,
            "defaultPosition": 0,
            "defaultDepth": 9,
            "defaultRole": 2,
        })),
    );
    assert_eq!(
        note,
        Note {
            text: "Stay in the hall.".to_owned(),
            interval: 3,
            place: Place::BeforePrompt,
            depth: 7,
            role: Role::User,
        }
    );
}

#[test]
fn a_key_the_chat_does_not_hold_falls_back_to_the_users_default() {
    let note = Note::read(
        Some(&metadata(json!({ "note_depth": 7 }))),
        &settings(json!({
            "default": "Stay outside.",
            "defaultInterval": 5,
            "defaultPosition": 0,
            "defaultDepth": 9,
            "defaultRole": 2,
        })),
    );
    assert_eq!(
        note,
        Note {
            text: "Stay outside.".to_owned(),
            interval: 5,
            place: Place::InPrompt,
            depth: 7,
            role: Role::Assistant,
        }
    );
}

/// `loadSettings` of `authors-note.js` ends each fallback in a constant of its
/// own, which is what a chat and a user who name nothing get.
#[test]
fn a_chat_and_settings_that_name_nothing_read_sillytaverns_own_defaults() {
    let note = Note::read(None, &settings(json!({})));
    assert_eq!(
        note,
        Note {
            text: String::new(),
            interval: 1,
            place: Place::InChat,
            depth: 4,
            role: Role::System,
        }
    );
}

/// `??` in `loadSettings` falls through for a missing key only, so a note the
/// user emptied stays empty rather than taking the default back.
#[test]
fn an_empty_note_in_the_chat_does_not_fall_back() {
    let note = Note::read(
        Some(&metadata(json!({ "note_prompt": "", "note_interval": 0 }))),
        &settings(json!({ "default": "Stay outside.", "defaultInterval": 5 })),
    );
    assert_eq!(note.text, "");
    assert_eq!(note.interval, 0);
}

#[test]
fn writing_the_note_leaves_every_other_metadata_key_where_it_was() {
    let mut fields = metadata(json!({
        "note_prompt": "Stay outside.",
        "tainted": true,
        "integrity": "ada",
    }));
    Note {
        text: "Stay in the hall.".to_owned(),
        interval: 3,
        place: Place::InChat,
        depth: 7,
        role: Role::Assistant,
    }
    .write(&mut fields);
    assert_eq!(
        Value::Object(fields),
        json!({
            "note_prompt": "Stay in the hall.",
            "tainted": true,
            "integrity": "ada",
            "note_interval": 3,
            "note_position": 1,
            "note_depth": 7,
            "note_role": 2,
        })
    );
}

#[test]
fn a_role_taverne_knows_no_name_for_is_written_back_as_it_was_read() {
    let note = Note::read(
        Some(&metadata(json!({ "note_role": 7, "note_position": 6 }))),
        &settings(json!({})),
    );
    let mut fields = Map::new();
    note.write(&mut fields);
    assert_eq!(fields["note_role"], json!(7));
    assert_eq!(fields["note_position"], json!(6));
}

/// `setFloatingPrompt` counts the messages the persona sent and inserts when
/// the interval divides that count. Below the interval it never inserts, and
/// an interval of zero or less turns the note off.
#[test]
fn the_interval_counts_the_messages_the_persona_sent() {
    let fires = |interval: i64, user_messages: usize| {
        Note {
            text: "Stay in the hall.".to_owned(),
            interval,
            place: Place::InChat,
            depth: 4,
            role: Role::System,
        }
        .fires(user_messages)
    };
    let mut wrong = Vec::new();
    let table = [
        (3, 0, false),
        (3, 1, false),
        (3, 2, false),
        (3, 3, true),
        (3, 4, false),
        (3, 6, true),
        (2, 2, true),
        (0, 4, false),
        (-1, 4, false),
    ];
    for (interval, sent, want) in table {
        if fires(interval, sent) != want {
            wrong.push(format!(
                "interval {interval} after {sent} sent: want {want}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// `setFloatingPrompt` counts one message whatever the chat holds when the
/// interval is one, so that note is in the prompt from the first turn.
#[test]
fn an_interval_of_one_puts_the_note_in_a_chat_nobody_has_written_in() {
    let note = Note {
        text: "Stay in the hall.".to_owned(),
        interval: 1,
        place: Place::InChat,
        depth: 4,
        role: Role::System,
    };
    assert!(note.fires(0));
    assert!(note.fires(5));
}

#[test]
fn a_characters_note_replaces_or_joins_the_chats_note() {
    let chara = |place: CharaPlace| CharaNote {
        text: "Signed, Zoe.".to_owned(),
        used: true,
        place,
    };
    assert_eq!(
        chara(CharaPlace::Replace).apply("Stay in the hall."),
        "Signed, Zoe."
    );
    assert_eq!(
        chara(CharaPlace::Before).apply("Stay in the hall."),
        "Signed, Zoe.\nStay in the hall."
    );
    assert_eq!(
        chara(CharaPlace::After).apply("Stay in the hall."),
        "Stay in the hall.\nSigned, Zoe."
    );
}

#[test]
fn a_characters_note_with_its_box_unchecked_leaves_the_chats_note_alone() {
    let chara = CharaNote {
        text: "Signed, Zoe.".to_owned(),
        used: false,
        place: CharaPlace::Replace,
    };
    assert_eq!(chara.apply("Stay in the hall."), "Stay in the hall.");
}

/// The entries are keyed by the card's picture file without its extension,
/// which is what `getCharaFilename` answers.
#[test]
fn a_characters_note_is_read_by_the_cards_file_name() {
    let settings = settings(json!({
        "chara": [
            { "name": "bob", "prompt": "Signed, Bob.", "useChara": false, "position": 1 },
            { "name": "zoe", "prompt": "Signed, Zoe.", "useChara": true, "position": 2 },
        ],
    }));
    assert_eq!(
        CharaNote::read(&settings, "zoe"),
        Some(CharaNote {
            text: "Signed, Zoe.".to_owned(),
            used: true,
            place: CharaPlace::After,
        })
    );
    assert_eq!(
        CharaNote::read(&settings, "bob"),
        Some(CharaNote {
            text: "Signed, Bob.".to_owned(),
            used: false,
            place: CharaPlace::Before,
        })
    );
    assert_eq!(CharaNote::read(&settings, "zoe.png"), None);
    assert_eq!(CharaNote::read(&settings, "ada"), None);
}

/// `setFloatingPrompt`'s `switch` ends in the replacing branch, so a number it
/// knows no place for replaces.
#[test]
fn a_place_taverne_knows_no_name_for_replaces_the_chats_note() {
    let settings = settings(json!({
        "chara": [{ "name": "zoe", "prompt": "Signed, Zoe.", "useChara": true, "position": 9 }],
    }));
    let found = CharaNote::read(&settings, "zoe").expect("the note is there");
    assert_eq!(found.place, CharaPlace::Replace);
    assert_eq!(found.apply("Stay in the hall."), "Signed, Zoe.");
}

/// The note is read out of and written back into the `chat_metadata` of a real
/// chat file, with every other key of the file and of the metadata where it
/// was and as it was.
#[test]
fn the_note_round_trips_through_a_chats_own_file() {
    let header = r#"{"user_name":"Ada","character_name":"Zoe","chat_metadata":{"integrity":"abc","note_prompt":"Stay outside.","x-note":[1,2]}}"#;
    let stored = format!("{header}\n{{\"name\":\"Zoe\",\"mes\":\"Hello.\"}}");
    let mut lines = parse(&stored);
    let chat = Chat::parse(&stored);
    let read = Note::read(
        chat.header().and_then(Header::metadata),
        &settings(json!({ "defaultDepth": 6 })),
    );
    assert_eq!(read.text, "Stay outside.");
    assert_eq!(read.depth, 6);

    let metadata = lines[0]["chat_metadata"]
        .as_object_mut()
        .expect("the header holds chat_metadata");
    Note {
        text: "Stay in the hall.".to_owned(),
        ..read
    }
    .write(metadata);
    assert_eq!(
        render(&lines),
        stored.replace(
            r#""note_prompt":"Stay outside.","x-note":[1,2]"#,
            r#""note_prompt":"Stay in the hall.","x-note":[1,2],"note_interval":1,"note_position":1,"note_depth":6,"note_role":0"#,
        )
    );
}
