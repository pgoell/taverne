use serde_json::Value;
use taverne::format::chat;
use taverne::store::data_dir::Kind;
use taverne::store::settings::personas::{self, Persona, Position, Role};

use super::{STORED, Scratch, stored};

fn header(line: &str) -> Value {
    chat::parse(&format!("{line}\n{{\"name\":\"Ada\",\"mes\":\"Hello\"}}"))
        .into_iter()
        .next()
        .expect("a chat header")
}

#[test]
fn reads_every_persona_in_the_order_they_are_listed() {
    let found = personas::all(&stored());

    let avatars: Vec<&str> = found
        .iter()
        .map(|persona| persona.avatar.as_str())
        .collect();
    assert_eq!(
        avatars,
        ["user-default.png", "ada.png", "はるか.png", "zoe.png"]
    );
    assert_eq!(
        found[1],
        Persona {
            avatar: "ada.png".to_owned(),
            name: "Ada Lovelace".to_owned(),
            description: "A mathematician who writes \"notes\" on an engine.\nShe takes her time."
                .to_owned(),
            position: Position::AtDepth,
            depth: 5,
            role: Role::User,
            lorebook: "Ada's world".to_owned(),
            title: "Engineer".to_owned(),
        }
    );
}

#[test]
fn fills_in_the_defaults_for_a_persona_with_no_description() {
    let found = personas::all(&stored());

    assert_eq!(
        found[3],
        Persona {
            avatar: "zoe.png".to_owned(),
            name: "Zoe".to_owned(),
            description: String::new(),
            position: Position::InPrompt,
            depth: 2,
            role: Role::System,
            lorebook: String::new(),
            title: String::new(),
        }
    );
}

#[test]
fn keeps_a_position_number_it_knows_no_place_for() {
    let found = personas::all(&stored());

    assert_eq!(found[2].position, Position::Other(42));
    assert_eq!(found[2].description, "教師。");
    assert_eq!(found[2].depth, 2);
    assert_eq!(found[2].role, Role::System);
}

#[test]
fn reads_the_selected_and_the_default_persona() {
    let settings = stored();

    assert_eq!(
        personas::active(&settings).map(|found| found.name),
        Some("User".to_owned())
    );
    assert_eq!(
        personas::default(&settings).map(|found| found.avatar),
        Some("ada.png".to_owned())
    );
}

#[test]
fn a_persona_locked_to_the_chat_wins_over_the_default() {
    let settings = stored();
    let locked = header("{\"user_name\":\"User\",\"chat_metadata\":{\"persona\":\"zoe.png\"}}");

    assert_eq!(
        personas::for_chat(&settings, &locked).map(|found| found.avatar),
        Some("zoe.png".to_owned())
    );
}

#[test]
fn falls_back_to_the_default_persona_without_a_lock() {
    let settings = stored();
    let loose = header("{\"user_name\":\"User\",\"chat_metadata\":{\"integrity\":\"abc\"}}");
    let gone = header("{\"user_name\":\"User\",\"chat_metadata\":{\"persona\":\"deleted.png\"}}");

    for found in [
        personas::for_chat(&settings, &loose),
        personas::for_chat(&settings, &gone),
    ] {
        assert_eq!(
            found.map(|persona| persona.avatar),
            Some("ada.png".to_owned())
        );
    }
}

#[test]
fn falls_back_to_the_selected_persona_without_a_default() {
    let mut settings = stored();
    settings.set(&["power_user", "default_persona"], Value::Null);
    let loose = header("{\"user_name\":\"User\"}");

    assert_eq!(
        personas::for_chat(&settings, &loose).map(|found| found.avatar),
        Some("user-default.png".to_owned())
    );
}

#[test]
fn selects_a_persona_and_leaves_every_other_key() {
    let mut settings = stored();

    let found = personas::set_active(&mut settings, "はるか.png").expect("a persona");

    assert_eq!(found.name, "はるか");
    assert_eq!(personas::active(&settings), Some(found));
    assert_eq!(
        settings.render(),
        STORED.replace(
            "\"user_avatar\": \"user-default.png\"",
            "\"user_avatar\": \"はるか.png\"",
        )
    );
}

#[test]
fn leaves_the_settings_alone_for_an_avatar_no_persona_has() {
    let mut settings = stored();

    assert!(personas::set_active(&mut settings, "deleted.png").is_none());
    assert_eq!(settings.render(), STORED);
}

#[test]
fn names_the_picture_in_the_user_avatars_folder() {
    let scratch = Scratch::new("picture");
    let data = scratch.open();
    let found = personas::default(&stored()).expect("a persona");

    let picture = found.picture(&data).expect("a picture path");

    assert_eq!(picture, data.path(Kind::UserAvatars).join("ada.png"));
}
