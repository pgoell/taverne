use axum::http::StatusCode;
use serde_json::{Value, json};
use taverne::store::settings::file::Settings;

use crate::{CARD, Fixture, get, put};

const SWITCH: &str = "/api/media/external";

fn overrides(fixture: &Fixture) -> (Value, Value) {
    let settings = fixture.settings();
    let power_user = settings["power_user"].clone();
    (
        power_user["external_media_allowed_overrides"].clone(),
        power_user["external_media_forbidden_overrides"].clone(),
    )
}

/// Puts both override lists in the settings, as SillyTavern leaves them once
/// the user has settled a card and a group.
fn settle(fixture: &Fixture, allowed: &[&str], forbidden: &[&str]) {
    Settings::change::<_, taverne::store::settings::file::SettingsError>(
        &fixture.data(),
        |settings| {
            settings.set(
                &["power_user", "external_media_allowed_overrides"],
                json!(allowed),
            );
            settings.set(
                &["power_user", "external_media_forbidden_overrides"],
                json!(forbidden),
            );
            Ok(())
        },
    )
    .expect("the overrides are written");
}

#[tokio::test]
async fn a_file_that_names_no_media_key_keeps_external_media_out() {
    let fixture = Fixture::new("media-defaults");

    let (status, body) = get(fixture.app(), SWITCH).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({"forbid": true, "allowed": [], "forbidden": []}),
        "SillyTavern defaults forbid_external_media to true"
    );
}

#[tokio::test]
async fn throwing_the_switch_writes_it_and_leaves_every_other_key() {
    let fixture = Fixture::new("media-switch");
    let before = fixture.text(&fixture.data().settings());

    let (status, body) = put(fixture.app(), SWITCH, json!({"forbid": false})).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["forbid"], false);
    assert_eq!(
        fixture.settings()["power_user"]["forbid_external_media"],
        false
    );
    assert_eq!(
        fixture.settings()["power_user"]["personas"]["ada.png"],
        "Ada Lovelace",
        "a key of another part of power_user changed"
    );
    assert!(
        before.len() < fixture.text(&fixture.data().settings()).len(),
        "the file shrank"
    );
    let (_, read) = get(fixture.app(), SWITCH).await;
    assert_eq!(read["forbid"], false, "the switch did not stay thrown");
}

#[tokio::test]
async fn a_card_that_allows_it_is_named_by_its_picture() {
    let fixture = Fixture::new("media-allow");

    let (status, body) = put(
        fixture.app(),
        &format!("{SWITCH}/{CARD}"),
        json!({"choice": "allowed"}),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["allowed"], json!([CARD]), "the answer names the card");
    assert_eq!(
        overrides(&fixture).0,
        json!(["Ada.png"]),
        "SillyTavern matches the card by its avatar file name"
    );
}

#[tokio::test]
async fn a_card_is_never_in_both_lists_at_once() {
    let fixture = Fixture::new("media-both");
    put(
        fixture.app(),
        &format!("{SWITCH}/{CARD}"),
        json!({"choice": "allowed"}),
    )
    .await;

    let (status, body) = put(
        fixture.app(),
        &format!("{SWITCH}/{CARD}"),
        json!({"choice": "forbidden"}),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["allowed"], json!([]));
    assert_eq!(body["forbidden"], json!([CARD]));
    assert_eq!(overrides(&fixture), (json!([]), json!(["Ada.png"])));
}

#[tokio::test]
async fn going_back_to_the_switch_takes_the_card_out_of_both_lists() {
    let fixture = Fixture::new("media-global");
    settle(&fixture, &["Ada.png"], &["Ada.png"]);

    let (status, body) = put(
        fixture.app(),
        &format!("{SWITCH}/{CARD}"),
        json!({"choice": "global"}),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["allowed"], json!([]));
    assert_eq!(body["forbidden"], json!([]));
    assert_eq!(overrides(&fixture), (json!([]), json!([])));
}

#[tokio::test]
async fn a_group_keeps_its_entry_and_is_left_out_of_the_card_lists() {
    let fixture = Fixture::new("media-group");
    settle(&fixture, &["group-7", "Zoe.png"], &[]);

    let (status, body) = put(
        fixture.app(),
        &format!("{SWITCH}/{CARD}"),
        json!({"choice": "allowed"}),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body["allowed"],
        json!(["Zoe", CARD]),
        "the group id carries no .png, so no card answers for it"
    );
    assert_eq!(
        overrides(&fixture).0,
        json!(["group-7", "Zoe.png", "Ada.png"]),
        "the group lost its entry"
    );
}

#[tokio::test]
async fn a_choice_taverne_knows_nothing_of_is_a_bad_request() {
    let fixture = Fixture::new("media-unknown");

    let (status, body) = put(
        fixture.app(),
        &format!("{SWITCH}/{CARD}"),
        json!({"choice": "sometimes"}),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "bad_request");
    assert_eq!(overrides(&fixture), (Value::Null, Value::Null));
}

const LOOK: &str = "/api/media/look";

#[tokio::test]
async fn replies_take_the_theme_until_told_otherwise() {
    let fixture = Fixture::new("media-look-default");

    let (status, body) = get(fixture.app(), LOOK).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({"look": "theme", "show_thinking": true, "show_internal_states": true, "show_cost": false})
    );
}

#[tokio::test]
async fn the_written_look_is_kept_in_taverne_s_own_extension_key() {
    let fixture = Fixture::new("media-look-written");

    let (status, body) = put(fixture.app(), LOOK, json!({"look": "written"})).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({"look": "written", "show_thinking": true, "show_internal_states": true, "show_cost": false})
    );
    assert_eq!(
        fixture.settings()["extension_settings"]["taverne"]["message_look"],
        "written"
    );
    let (_, read) = get(fixture.app(), LOOK).await;
    assert_eq!(
        read,
        json!({"look": "written", "show_thinking": true, "show_internal_states": true, "show_cost": false})
    );
}

#[tokio::test]
async fn thinking_internal_states_and_cost_toggles_update_independently() {
    let fixture = Fixture::new("media-look-toggles");

    let (status, body) = put(fixture.app(), LOOK, json!({"show_thinking": false})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({"look": "theme", "show_thinking": false, "show_internal_states": true, "show_cost": false})
    );

    let (status, body) = put(fixture.app(), LOOK, json!({"show_internal_states": false})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({"look": "theme", "show_thinking": false, "show_internal_states": false, "show_cost": false})
    );

    let (status, body) = put(fixture.app(), LOOK, json!({"show_cost": true})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({"look": "theme", "show_thinking": false, "show_internal_states": false, "show_cost": true})
    );
    assert_eq!(
        fixture.settings()["extension_settings"]["taverne"]["show_thinking"],
        false
    );
    assert_eq!(
        fixture.settings()["extension_settings"]["taverne"]["show_internal_states"],
        false
    );
    assert_eq!(
        fixture.settings()["extension_settings"]["taverne"]["show_cost"],
        true
    );
}

#[tokio::test]
async fn a_look_no_one_knows_is_refused() {
    let fixture = Fixture::new("media-look-unknown");

    let (status, _) = put(fixture.app(), LOOK, json!({"look": "neon"})).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
}
