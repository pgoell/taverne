//! Where triggered lorebook entries go while the prefix is kept stable.

use axum::http::StatusCode;
use serde_json::{Value, json};
use taverne::store::data_dir::Kind;
use taverne::store::settings::file::Settings;
use taverne::store::worlds::{Worlds, set_global};

use super::{CLAUDE, lock_in_prompt_persona, plain};
use crate::ask;
use crate::chats::reply::{Scene, done, quick};

const LORE: &str = "The Brass Lantern serves hot cider.";

/// A scene whose one global book holds [`LORE`] under the key `lantern` at
/// `place`.
async fn lantern(label: &str, place: Value) -> (Scene, String) {
    let answers = vec![quick(&["One."], 0), quick(&["Two."], 80)];
    let (scene, revision) = Scene::new(label, answers).await;
    let data = scene.fixture.data();
    let mut entry = json!({
        "uid": 1,
        "comment": "Tavern",
        "key": ["lantern"],
        "content": LORE,
    });
    for (key, value) in place.as_object().unwrap() {
        entry[key] = value.clone();
    }
    Worlds::new(&data)
        .save("Lanterns", &json!({"entries": {"1": entry}}))
        .unwrap();
    let mut settings = Settings::read(&data).unwrap();
    set_global(&mut settings, &["Lanterns".to_owned()]);
    settings.save(&data).unwrap();
    (scene, revision)
}

/// A turn that triggers nothing and then one that triggers the book: the last
/// request, and whether it broke the cache.
async fn two_turns(scene: &Scene, revision: &str) -> (Vec<Value>, Value) {
    let first = scene
        .reply(json!({"revision": revision, "text": "Evening.", "model": CLAUDE}))
        .await;
    let second = scene
        .reply(json!({
            "revision": done(&first)["revision"],
            "text": "Light the lantern.",
            "model": CLAUDE,
        }))
        .await;
    (
        plain(scene.fake.bodies().last().unwrap()),
        done(&second)["cache_break"].clone(),
    )
}

fn holds(message: &Value, text: &str) -> bool {
    message["content"].as_str().unwrap().contains(text)
}

#[tokio::test]
async fn a_triggered_outlet_entry_goes_below_the_history() {
    let (scene, revision) = lantern(
        "reply-lore-outlet",
        json!({"position": 7, "outletName": "tavern"}),
    )
    .await;
    let path = scene
        .fixture
        .data()
        .file(Kind::OpenAiSettings, &["Default.json"])
        .unwrap();
    let mut preset: Value = serde_json::from_str(&scene.fixture.text(&path)).unwrap();
    for prompt in preset["prompts"].as_array_mut().unwrap() {
        if prompt["identifier"] == "main" {
            prompt["content"] = json!("You are {{char}}. {{outlet::tavern}}");
        }
    }
    std::fs::write(&path, preset.to_string()).unwrap();
    let revision = lock_in_prompt_persona(&scene, revision).await;

    let (sent, cache_break) = two_turns(&scene, &revision).await;

    assert_eq!(cache_break, Value::Null);
    let (last, before) = sent.split_last().unwrap();
    assert!(holds(last, LORE), "{sent:?}");
    assert!(
        !before.iter().any(|message| holds(message, LORE)),
        "{sent:?}"
    );
}

/// The note goes in every `interval`th message of the user's, and the entries
/// around it only with it.
#[tokio::test]
async fn entries_around_the_note_go_in_only_when_the_note_does() {
    for (interval, goes_in) in [(1, true), (2, true), (3, false)] {
        for position in [2, 3] {
            let (scene, revision) = lantern(
                &format!("reply-lore-note-{interval}-{position}"),
                json!({"position": position}),
            )
            .await;
            lock_in_prompt_persona(&scene, revision.clone()).await;
            let (_, page) = ask(scene.app.clone(), "GET", &scene.path(""), None).await;
            let (status, noted) = ask(
                scene.app.clone(),
                "PUT",
                &scene.path("/note"),
                Some(json!({
                    "revision": page["revision"],
                    "prompt": "Foggy night.",
                    "interval": interval,
                    "position": 1,
                    "depth": 0,
                    "role": 0,
                })),
            )
            .await;
            assert_eq!(status, StatusCode::OK, "{noted}");

            let (sent, _) = two_turns(&scene, noted["revision"].as_str().unwrap()).await;

            let found = sent.iter().any(|message| holds(message, LORE));
            assert_eq!(found, goes_in, "every {interval}, at {position}: {sent:?}");
        }
    }
}

async fn lore_macros_once(position: u8, note_position: u8) {
    let (scene, revision) = lantern(
        "lore-macros-once",
        json!({"position":position, "constant":true, "depth":0,
            "content": r"Count {{incvar::n}} \{\{incvar::n\}\}"}),
    )
    .await;
    let (status, noted) = ask(
        scene.app.clone(),
        "PUT",
        &scene.path("/note"),
        Some(
            json!({"revision":revision, "prompt":"Note {{incvar::note}}", "interval":1,
            "position":note_position, "depth":0, "role":0}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{noted}");
    scene
        .reply(json!({"revision":noted["revision"], "text":"lantern", "model":CLAUDE}))
        .await;
    let sent = plain(&scene.fake.bodies()[0]);
    let file = scene.file();
    let vars = file.header().unwrap().variables().unwrap();
    assert_eq!(vars["n"], 1, "{sent:?}");
    assert_eq!(vars["note"], 1);
    assert!(
        sent.iter()
            .any(|message| holds(message, "Count 1 {{incvar::n}}")),
        "{sent:?}"
    );
}

#[tokio::test]
async fn lore_at_depth_runs_macros_once() {
    lore_macros_once(4, 1).await;
}

#[tokio::test]
async fn lore_around_the_authors_note_runs_macros_once() {
    for position in [2, 3] {
        for note_position in [0, 1, 2] {
            lore_macros_once(position, note_position).await;
        }
    }
}
