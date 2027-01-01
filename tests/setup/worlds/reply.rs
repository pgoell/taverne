use axum::http::StatusCode;
use serde_json::json;

use crate::ask;
use crate::chats::BEA;
use crate::chats::reply::{MODEL, Scene, done, quick};

#[tokio::test]
async fn lorebooks_wire_st_settings_persona_charlore_tags_outlets_and_examples() {
    let (scene, revision) = Scene::new("reply-lore-e2e", vec![quick(&["Noted."], 0)]).await;
    let data = scene.fixture.data();
    let worlds = taverne::store::worlds::Worlds::new(&data);
    worlds
        .save(
            "GlobalST",
            &json!({"entries": {
                "0": {
                    "uid": 0, "key": ["signal"], "content": "Triggered recursive_key",
                    "order": 200, "position": 0
                },
                "1": {
                    "uid": 1, "key": ["recursive_key"], "content": "Outlet lore text.",
                    "order": 150, "position": 7, "outletName": "custom_slot"
                },
                "2": {
                    "uid": 2, "constant": true, "content": "Tagged lore text.",
                    "order": 100, "position": 0,
                    "characterFilter": {"names": [], "tags": ["t-bea"], "isExclude": false}
                },
                "3": {
                    "uid": 3, "constant": true, "content": "<START>\n{{user}}: Hi?\n{{char}}: Example from lore.",
                    "order": 50, "position": 5
                }
            }}),
        )
        .unwrap();
    worlds
        .save(
            "PersonaBook",
            &json!({"entries": {
                "0": {"uid": 0, "constant": true, "content": "Persona lore fact.", "order": 100, "position": 1}
            }}),
        )
        .unwrap();
    worlds
        .save(
            "ExtraCharBook",
            &json!({"entries": {
                "0": {"uid": 0, "constant": true, "content": "Extra char lore fact.", "order": 90, "position": 1}
            }}),
        )
        .unwrap();

    let characters = taverne::store::characters::Characters::new(data.clone());
    characters
        .change(BEA, |card| {
            card.description = "Desc {{outlet::custom_slot}}".to_owned();
        })
        .unwrap();

    let mut settings = taverne::store::settings::file::Settings::read(&data).unwrap();
    settings.set(
        &["world_info_settings"],
        json!({
            "world_info": {
                "globalSelect": ["GlobalST"],
                "charLore": [{"name": BEA, "extraBooks": ["ExtraCharBook"]}]
            },
            "world_info_depth": 4,
            "world_info_budget": 25,
            "world_info_recursive": true,
            "world_info_include_names": true,
            "world_info_case_sensitive": false,
            "world_info_match_whole_words": true
        }),
    );
    settings.set(&["tag_map", &format!("{BEA}.png")], json!(["t-bea"]));
    settings.set(
        &["power_user", "persona_descriptions", "ada.png", "lorebook"],
        json!("PersonaBook"),
    );
    settings.set(&["user_avatar"], json!("ada.png"));
    settings.set(
        &["extension_settings", "taverne", "caching"],
        json!({"stabilizePrefix": false}),
    );
    settings.save(&data).unwrap();

    let events = scene
        .reply(json!({"revision": revision, "text": "Here is the signal.", "model": MODEL}))
        .await;
    assert_eq!(done(&events)["message"]["mes"], "Noted.");

    let sent = scene.fake.bodies()[0]["messages"]
        .as_array()
        .unwrap()
        .clone();
    let combined: String = sent
        .iter()
        .filter_map(|m| m["content"].as_str())
        .collect::<Vec<_>>()
        .join("\n---\n");
    assert!(combined.contains("Triggered recursive_key"), "{combined}");
    assert!(combined.contains("Desc Outlet lore text."), "{combined}");
    assert!(combined.contains("Tagged lore text."), "{combined}");
    assert!(combined.contains("Persona lore fact."), "{combined}");
    assert!(combined.contains("Extra char lore fact."), "{combined}");
    assert!(combined.contains("Example from lore."), "{combined}");
}

#[tokio::test]
async fn impersonate_persists_started_timed_world_info_effects() {
    let (scene, revision) =
        Scene::new("reply-impersonate-timers", vec![quick(&["Draft."], 0)]).await;
    let data = scene.fixture.data();
    taverne::store::worlds::Worlds::new(&data)
        .save(
            "StickyBook",
            &json!({"entries": {
                "0": {"uid": 0, "constant": true, "content": "Sticky fact.", "sticky": 3}
            }}),
        )
        .unwrap();
    let mut settings = taverne::store::settings::file::Settings::read(&data).unwrap();
    taverne::store::worlds::set_global(&mut settings, &["StickyBook".to_owned()]);
    settings.save(&data).unwrap();

    let events = scene
        .reply(json!({"revision": revision, "kind": "impersonate", "model": MODEL}))
        .await;
    assert_eq!(done(&events)["text"], "Draft.");

    let header = scene.file();
    let timers = header
        .header()
        .and_then(|h| h.metadata())
        .and_then(|m| m.get("timedWorldInfo"))
        .expect("timedWorldInfo persisted");
    assert!(timers["sticky"]["StickyBook.0"].is_object(), "{timers}");
}

#[tokio::test]
async fn prompt_preview_reports_activated_lorebook_entries() {
    let (scene, _) = Scene::new("reply-prompt-lore", vec![]).await;
    let data = scene.fixture.data();
    taverne::store::worlds::Worlds::new(&data)
        .save(
            "InspectorBook",
            &json!({"entries": {
                "7": {
                    "uid": 7,
                    "comment": "Tower",
                    "constant": true,
                    "content": "The watchtower stands tall.",
                    "position": 0
                }
            }}),
        )
        .unwrap();
    let (status, _) = ask(
        scene.app.clone(),
        "PUT",
        &scene.path("/world"),
        Some(json!({"name": "InspectorBook"})),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, page) = ask(scene.app.clone(), "GET", &scene.path(""), None).await;
    let revision = page["revision"].as_str().unwrap();

    let (status, shown) = ask(
        scene.app.clone(),
        "POST",
        &scene.path("/reply/prompt"),
        Some(json!({"revision": revision, "model": MODEL})),
    )
    .await;

    assert_eq!(status, StatusCode::OK, "{shown}");
    assert_eq!(shown["lore_over_budget"], false);
    assert_eq!(shown["lore"].as_array().unwrap().len(), 1);
    assert_eq!(shown["lore"][0]["book"], "InspectorBook");
    assert_eq!(shown["lore"][0]["uid"], 7);
    assert_eq!(shown["lore"][0]["title"], "Tower");
    assert_eq!(shown["lore"][0]["place"], "Before character");
    assert!(shown["lore"][0]["tokens"].as_u64().unwrap() > 0);
}

#[tokio::test]
async fn extracted_embedded_book_with_colon_in_name_injects_entry_once() {
    let (scene, revision) = Scene::new("reply-colon-extract", vec![quick(&["Okay."], 0)]).await;
    let data = scene.fixture.data();
    let characters = taverne::store::characters::Characters::new(data.clone());
    characters
        .change(BEA, |card| {
            card.character_book = Some(json!({
                "name": "Lore: Town",
                "entries": [{
                    "id": 1,
                    "name": "Town Gate",
                    "keys": ["gate"],
                    "content": "The town gate closes at dusk.",
                    "enabled": true,
                    "constant": true
                }]
            }));
        })
        .unwrap();

    let (status, extracted) = ask(
        scene.app.clone(),
        "POST",
        &format!("/api/characters/{BEA}/world"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{extracted}");
    assert_eq!(
        extracted["card"]["data"]["extensions"]["world"],
        "Lore Town"
    );

    let events = scene
        .reply(json!({"revision": revision, "text": "Look at the gate.", "model": MODEL}))
        .await;
    assert_eq!(done(&events)["message"]["mes"], "Okay.");

    let combined: String = scene.fake.bodies()[0]["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|m| m["content"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(
        combined.matches("The town gate closes at dusk.").count(),
        1,
        "{combined}"
    );
}
