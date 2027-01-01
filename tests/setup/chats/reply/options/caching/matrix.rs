use axum::http::StatusCode;
use serde_json::{Value, json};
use taverne::store::settings::file::Settings;
use taverne::store::settings::personas::Position;
use taverne::store::worlds::{self, Worlds};

use super::{CLAUDE, cache_settings, marked, plain};
use crate::ask;
use crate::chats::reply::{Scene, done, quick};

const TURNS: usize = 16;
const LORE: &str = "The gate opens at dawn.";
const NOTE: &str = "Keep the pace slow.";
const PERSONA: &str = "I am the gatekeeper.";

async fn scenario(position: i64, persona: Position) -> (Scene, Value) {
    let answers = (0..TURNS)
        .map(|turn| quick(&[&format!("Answer {turn}.")], 0))
        .collect();
    let (scene, revision) = Scene::new("cache-matrix", answers).await;
    let data = scene.fixture.data();
    Worlds::new(&data)
        .save(
            "Town",
            &json!({"entries": {
                "0": {"constant": true, "content": "The town is walled.", "position": 0},
                "1": {"key": ["lantern"], "content": LORE, "position": position, "depth": 5}
            }}),
        )
        .unwrap();
    let mut settings = Settings::read(&data).unwrap();
    worlds::set_global(&mut settings, &["Town".to_owned()]);
    settings.set(&["world_info_settings", "world_info_depth"], json!(1));
    settings.set(
        &["power_user", "persona_descriptions", "ada.png"],
        json!({"description": PERSONA, "position": persona.number(), "depth": 5, "role": 0}),
    );
    settings.save(&data).unwrap();
    (scene, revision.into())
}

fn question(turn: usize) -> String {
    let topic = if turn % 3 == 1 { "lantern" } else { "river" };
    format!("Question {turn} about the {topic}.")
}

#[tokio::test]
async fn lore_positions_cross_persona_positions_with_a_note_and_changing_summary() {
    for position in [0, 1, 4] {
        for persona in [Position::InPrompt, Position::AtDepth] {
            let (scene, revision) = scenario(position, persona).await;
            let (status, noted) = ask(
                scene.app.clone(),
                "PUT",
                &scene.path("/note"),
                Some(json!({"revision": revision, "prompt": NOTE, "interval": 1,
                    "position": 1, "depth": 4, "role": 0})),
            )
            .await;
            assert_eq!(status, StatusCode::OK, "{noted}");
            let mut revision = noted["revision"].clone();
            for turn in 0..TURNS {
                if turn == 4 || turn == 10 {
                    let (status, written) = ask(
                        scene.app.clone(),
                        "PUT",
                        &scene.path("/summary"),
                        Some(json!({"revision": revision, "text": format!("Chapter {turn}.")})),
                    )
                    .await;
                    assert_eq!(status, StatusCode::OK, "{written}");
                    revision = written["revision"].clone();
                }
                let events = scene
                    .reply(json!({
                        "revision": revision, "text": question(turn), "model": CLAUDE
                    }))
                    .await;
                assert_eq!(
                    done(&events)["cache_break"],
                    Value::Null,
                    "{position} {persona:?} {turn}"
                );
                revision = done(&events)["revision"].clone();
            }
            check_turns(&scene.fake.bodies());
        }
    }
}

fn check_turns(bodies: &[Value]) {
    assert_eq!(bodies.len(), TURNS);
    for (turn, body) in bodies.iter().enumerate() {
        let messages = plain(body);
        let system = messages
            .iter()
            .take_while(|m| m["role"] == "system")
            .count();
        let prefix = &messages[..system];
        assert!(
            prefix.iter().any(|m| m["content"] == PERSONA),
            "{messages:?}"
        );
        assert!(prefix.iter().any(|m| m["content"] == "The town is walled."));
        let tail = messages.last().unwrap()["content"].as_str().unwrap();
        assert!(tail.contains(NOTE));
        assert_eq!(tail.contains(LORE), turn % 3 == 1, "turn {turn}: {tail}");
        if turn >= 4 {
            assert!(tail.contains(if turn < 10 {
                "Chapter 4."
            } else {
                "Chapter 10."
            }));
        }
        let mut expected = vec![system - 1];
        for prior in turn.saturating_sub(2)..turn {
            let text = question(prior);
            expected.push(messages.iter().position(|m| m["content"] == text).unwrap());
        }
        assert_eq!(marked(body), expected, "turn {turn}");
        if turn > 0 {
            let previous = &bodies[turn - 1];
            let end = *marked(previous).last().unwrap();
            assert!(marked(body).contains(&end));
            assert_eq!(messages[..=end], plain(previous)[..=end]);
        }
    }
}

#[tokio::test]
async fn without_stabilization_each_lore_hit_reports_the_affected_marker() {
    for (position, marker) in [(0, "worldInfoBefore"), (1, "worldInfoAfter")] {
        let (scene, mut revision) = scenario(position, Position::InPrompt).await;
        cache_settings(&scene, json!({"stabilizePrefix": false}));
        let mut breaks = Vec::new();
        for turn in 0..TURNS {
            let events = scene
                .reply(json!({
                    "revision": revision, "text": question(turn), "model": CLAUDE
                }))
                .await;
            revision = done(&events)["revision"].clone();
            breaks.push(done(&events)["cache_break"].clone());
        }
        let bodies = scene.fake.bodies();
        for (turn, pair) in bodies.windows(2).enumerate() {
            let found = &breaks[turn + 1];
            let side = match turn % 3 {
                0 => "now",
                1 => "was",
                _ => {
                    assert!(found.is_null(), "{found}");
                    continue;
                }
            };
            assert_eq!(
                found[side],
                json!({"kind":"prompt", "identifier": marker}),
                "{found}"
            );
            let at = found["at"].as_u64().unwrap() as usize;
            assert!(at <= *marked(&pair[0]).last().unwrap());
            let (before, now) = (plain(&pair[0]), plain(&pair[1]));
            assert_eq!(before[..at], now[..at]);
            assert_ne!(before[at], now[at]);
        }
    }
}

#[tokio::test]
async fn edits_and_swipes_break_at_the_changed_message_and_regeneration_reuses_the_prompt() {
    let (scene, mut revision) = scenario(4, Position::InPrompt).await;
    let mut breaks = Vec::new();
    for turn in 0..TURNS {
        let change = match turn {
            10 => Some((
                "/messages/3",
                json!({"revision":revision, "text":"Edited."}),
            )),
            12 => Some((
                "/messages/10/swipe",
                json!({"revision":revision, "swipe":0}),
            )),
            _ => None,
        };
        if let Some((path, body)) = change {
            let (status, changed) =
                ask(scene.app.clone(), "PUT", &scene.path(path), Some(body)).await;
            assert_eq!(status, StatusCode::OK, "{changed}");
            revision = changed["revision"].clone();
        }
        let request = match turn {
            4 => json!({"revision":revision, "model":CLAUDE, "kind":"regenerate"}),
            6 => json!({"revision":revision, "model":CLAUDE, "kind":"swipe"}),
            _ => json!({"revision":revision, "model":CLAUDE, "text":format!("Turn {turn}.")}),
        };
        let events = scene.reply(request).await;
        revision = done(&events)["revision"].clone();
        breaks.push(done(&events)["cache_break"].clone());
    }
    let bodies = scene.fake.bodies();
    assert_eq!(bodies.len(), TURNS);
    for turn in [4, 6] {
        assert_eq!(bodies[turn - 1]["messages"], bodies[turn]["messages"]);
        let previous = plain(&bodies[turn]);
        let next = plain(&bodies[turn + 1]);
        assert_eq!(next[..previous.len()], previous);
        assert_eq!(next[previous.len()]["content"], format!("Answer {turn}."));
    }
    for (turn, found) in breaks.iter().enumerate() {
        let (index, replacement) = match turn {
            10 => (3, "Edited."),
            12 => (10, "Answer 5."),
            _ => {
                assert!(found.is_null(), "turn {turn}: {found}");
                continue;
            }
        };
        let before = plain(&bodies[turn - 1]);
        let now = plain(&bodies[turn]);
        let at = now
            .iter()
            .position(|m| m["content"] == replacement)
            .unwrap();
        assert_eq!(before[..at], now[..at]);
        assert_ne!(before[at], now[at]);
        assert!(at <= *marked(&bodies[turn - 1]).last().unwrap());
        let source = json!({"kind":"chat_message", "index":index});
        assert_eq!(*found, json!({"at":at, "was":source, "now":source}));
    }
}
