use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::{Fixture, get, put};

const SETTINGS: &str = "/api/speech/settings";

/// Writes `tts` into the fixture's `settings.json` as SillyTavern would have
/// left it.
fn stored(fixture: &Fixture, tts: Value) {
    let mut held = fixture.settings();
    held["extension_settings"]["tts"] = tts;
    let data = fixture.data();
    data.write(&data.settings(), &mut held.to_string().as_bytes())
        .unwrap();
}

#[tokio::test]
async fn settings_read_at_their_defaults() {
    let fixture = Fixture::new("speech-settings-defaults");

    let (status, settings) = get(fixture.app(), SETTINGS).await;

    assert_eq!(status, StatusCode::OK, "{settings}");
    assert_eq!(settings["enabled"], false);
    assert_eq!(settings["currentProvider"], "System");
    assert_eq!(settings["auto_generation"], true);
    assert_eq!(settings["narrate_quoted_only"], false);
    assert_eq!(settings["skip_codeblocks"], false);
    assert_eq!(settings["skip_tags"], false);
    assert_eq!(
        settings["System"],
        json!({"voiceMap": {}, "rate": 1.0, "pitch": 1.0})
    );
}

#[tokio::test]
async fn the_answer_names_each_setting_the_schema_names() {
    let fixture = Fixture::new("speech-settings-schema");
    let (_, settings) = get(fixture.app(), SETTINGS).await;
    let (_, document) = get(fixture.app(), "/api/openapi.json").await;

    let schemas = &document["components"]["schemas"];
    let mut named: Vec<&String> = schemas["speech.Settings"]["properties"]
        .as_object()
        .unwrap()
        .keys()
        .collect();
    let mut answered: Vec<&String> = settings.as_object().unwrap().keys().collect();
    named.sort();
    answered.sort();
    assert_eq!(answered, named);

    let mut inner: Vec<&String> = schemas["speech.System"]["properties"]
        .as_object()
        .unwrap()
        .keys()
        .collect();
    let mut spoken: Vec<&String> = settings["System"].as_object().unwrap().keys().collect();
    inner.sort();
    spoken.sort();
    assert_eq!(spoken, inner);
}

#[tokio::test]
async fn a_change_round_trips_and_keeps_the_settings_it_does_not_name() {
    let fixture = Fixture::new("speech-settings-change");
    stored(
        &fixture,
        json!({
            "narrate_user": true,
            "periodic_auto_generation": true,
            "ElevenLabs": {"voiceMap": {"Ada": "Rachel"}},
            "System": {"rate": 1.4, "unknown": 3},
        }),
    );

    let (status, settings) = put(
        fixture.app(),
        SETTINGS,
        json!({
            "enabled": true,
            "narrate_quoted_only": true,
            "System": {"voiceMap": {"Ada": "Alice", "[Default Voice]": "disabled"}},
        }),
    )
    .await;

    assert_eq!(status, StatusCode::OK, "{settings}");
    assert_eq!(settings["enabled"], true);
    assert_eq!(settings["narrate_quoted_only"], true);
    assert_eq!(settings["narrate_user"], true);
    assert_eq!(settings["System"]["rate"], 1.4);
    assert_eq!(settings["System"]["voiceMap"]["Ada"], "Alice");

    let (_, read) = get(fixture.app(), SETTINGS).await;
    assert_eq!(read, settings);

    let stored = &fixture.settings()["extension_settings"]["tts"];
    assert_eq!(stored["periodic_auto_generation"], true);
    assert_eq!(stored["ElevenLabs"], json!({"voiceMap": {"Ada": "Rachel"}}));
    assert_eq!(stored["System"]["unknown"], 3);
    assert_eq!(
        stored["System"]["voiceMap"],
        json!({"Ada": "Alice", "[Default Voice]": "disabled"})
    );
}

#[tokio::test]
async fn a_voice_map_sillytavern_wrote_as_text_reads_as_an_object() {
    let fixture = Fixture::new("speech-settings-voice-text");
    stored(
        &fixture,
        json!({"System": {"voiceMap": "Ada:Alice,You: Daniel"}}),
    );

    let (_, settings) = get(fixture.app(), SETTINGS).await;

    assert_eq!(
        settings["System"]["voiceMap"],
        json!({"Ada": "Alice", "You": "Daniel"})
    );
}

#[tokio::test]
async fn a_change_naming_an_unknown_setting_is_refused() {
    let fixture = Fixture::new("speech-settings-unknown");

    let (status, _) = put(fixture.app(), SETTINGS, json!({"skip_tag": true})).await;

    assert!(status.is_client_error(), "{status}");
    assert!(
        fixture.settings()["extension_settings"]
            .get("tts")
            .is_none()
    );
}
