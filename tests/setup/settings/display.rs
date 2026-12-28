use axum::http::StatusCode;
use serde_json::{Value, json};
use taverne::store::data_dir::Kind;
use taverne::store::settings::file::Settings;

use crate::{CARD, Fixture, get, named, put};

const SCRIPTS: &str = "/api/regex/display";

fn finds(body: &Value) -> Vec<&str> {
    body["scripts"]
        .as_array()
        .expect("a list of scripts")
        .iter()
        .map(|script| script["find"].as_str().expect("a find pattern"))
        .collect()
}

fn script(find: &str, extra: &Value) -> Value {
    let mut made = json!({"id": find, "scriptName": find, "findRegex": find, "replaceString": "x", "placement": [2]});
    for (key, value) in extra.as_object().expect("an object") {
        made[key] = value.clone();
    }
    made
}

fn change(fixture: &Fixture, edit: impl FnOnce(&mut Settings)) {
    let data = fixture.data();
    let mut settings = Settings::read(&data).expect("the settings are read");
    edit(&mut settings);
    settings.save(&data).expect("the settings are written");
}

/// Only the scripts that SillyTavern runs as it shows a message come back:
/// those marked to change the display only, and not turned off.
#[tokio::test]
async fn only_enabled_display_scripts_are_listed() {
    let fixture = Fixture::new("display-scripts");
    change(&fixture, |settings| {
        settings.set(
            &["extension_settings", "regex"],
            json!([
                script(
                    "/<orange:(\\w+)>/g",
                    &json!({"markdownOnly": true, "trimStrings": ["\""]})
                ),
                script("/stored/g", &json!({})),
                script("/off/g", &json!({"markdownOnly": true, "disabled": true})),
                script("/prompt/g", &json!({"promptOnly": true})),
            ]),
        );
    });

    let (status, body) = get(fixture.app(), SCRIPTS).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(finds(&body), ["/<orange:(\\w+)>/g"]);
    assert_eq!(body["scripts"][0]["trim"], json!(["\""]));
    assert_eq!(body["scripts"][0]["placement"], json!([2]));
    assert_eq!(body["scripts"][0]["substitute"], "none");
}

/// A preset's scripts and a card's run once the settings allow them, after
/// the settings' own, as SillyTavern orders them.
#[tokio::test]
async fn allowed_preset_and_card_scripts_follow_the_settings_own() {
    let fixture = Fixture::new("display-sources");
    let data = fixture.data();
    let path = named(&data, Kind::OpenAiSettings, "Default.json");
    let mut preset: Value = serde_json::from_str(&fixture.text(&path)).expect("a preset");
    preset["extensions"] =
        json!({"regex_scripts": [script("/preset/g", &json!({"markdownOnly": true}))]});
    data.write(&path, &mut preset.to_string().as_bytes())
        .expect("the preset is written");
    let characters = taverne::store::characters::Characters::new(data.clone());
    let mut card = characters.read(CARD).expect("the card").card;
    card.extensions.unknown.insert(
        "regex_scripts".to_owned(),
        json!([script("/card/g", &json!({"markdownOnly": true}))]),
    );
    characters.edit(CARD, &card).expect("the card is written");
    change(&fixture, |settings| {
        settings.set(
            &["extension_settings", "regex"],
            json!([script("/own/g", &json!({"markdownOnly": true}))]),
        );
    });

    let (_, before) = get(fixture.app(), &format!("{SCRIPTS}?card={CARD}")).await;
    change(&fixture, |settings| {
        settings.set(
            &["extension_settings", "preset_allowed_regex"],
            json!({"openai": ["Default"]}),
        );
        settings.set(
            &["extension_settings", "character_allowed_regex"],
            json!([format!("{CARD}.png")]),
        );
    });
    let (_, after) = get(fixture.app(), &format!("{SCRIPTS}?card={CARD}")).await;
    let (_, group) = get(fixture.app(), SCRIPTS).await;

    assert_eq!(finds(&before), ["/own/g"]);
    assert_eq!(before["unallowed"].as_array().expect("unallowed").len(), 2);
    assert_eq!(finds(&after), ["/own/g", "/preset/g", "/card/g"]);
    assert_eq!(after["unallowed"], json!([]));
    assert_eq!(finds(&group), ["/own/g", "/preset/g"]);
}

/// Global scripts can be toggled and bundled preset/card scripts can be
/// allowed or disallowed through the regex settings routes, including for
/// text completion presets.
#[tokio::test]
async fn manages_display_script_toggles_and_allowlists() {
    let fixture = Fixture::new("display-manage");
    let data = fixture.data();
    let tc_path = named(&data, Kind::TextGenSettings, "Warm.json");
    data.write(
        &tc_path,
        &mut json!({
            "extensions": {
                "regex_scripts": [script("/tc/g", &json!({"markdownOnly": true}))]
            }
        })
        .to_string()
        .as_bytes(),
    )
    .expect("the textgen preset is written");
    change(&fixture, |settings| {
        settings.set(&["main_api"], json!("textgenerationwebui"));
        settings.set(&["textgenerationwebui_settings", "preset"], json!("Warm"));
        settings.set(
            &["extension_settings", "regex"],
            json!([script(
                "/global/g",
                &json!({"id": "g1", "markdownOnly": true})
            )]),
        );
    });

    let (status, before) = get(fixture.app(), SCRIPTS).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(finds(&before), ["/global/g"]);
    assert_eq!(before["unallowed"][0]["name"], "Warm");
    assert_eq!(before["unallowed"][0]["api"], "textgenerationwebui");

    let (status, overview) = put(
        fixture.app(),
        "/api/regex/allow",
        json!({"kind": "preset", "api": "textgenerationwebui", "name": "Warm", "allowed": true}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(overview["active_preset"]["allowed"], true);

    let (status, toggled) = put(
        fixture.app(),
        "/api/regex/scripts/g1",
        json!({"disabled": true}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(toggled["global"][0]["disabled"], true);

    let (_, after) = get(fixture.app(), SCRIPTS).await;
    assert_eq!(finds(&after), ["/tc/g"]);
    assert_eq!(after["unallowed"], json!([]));

    change(&fixture, |settings| {
        settings.set(
            &["extension_settings", "disabledExtensions"],
            json!(["regex"]),
        );
        settings.set(&["extension_settings", "preset_allowed_regex"], json!({}));
    });
    let (_, disabled) = get(fixture.app(), SCRIPTS).await;
    assert_eq!(finds(&disabled), Vec::<&str>::new());
    assert_eq!(disabled["unallowed"], json!([]));
}
