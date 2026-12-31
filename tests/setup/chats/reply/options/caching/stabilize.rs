use axum::http::StatusCode;
use serde_json::{Value, json};
use taverne::store::data_dir::Kind;

use super::{CLAUDE, lock_in_prompt_persona, marked, plain};
use crate::ask;
use crate::chats::BEA;
use crate::chats::reply::{Scene, done, quick};

#[tokio::test]
async fn dynamic_lorebook_entries_are_deferred_so_they_do_not_break_the_cached_prefix() {
    let answers = vec![
        quick(&["One."], 0),
        quick(&["Two."], 80),
        quick(&["Three."], 90),
        quick(&["Four."], 95),
    ];
    let (scene, revision) = Scene::new("reply-lore-cache", answers).await;
    let data = scene.fixture.data();
    taverne::store::worlds::Worlds::new(&data)
        .save(
            "CacheLore",
            &json!({"entries": {
                "0": {
                    "uid": 0,
                    "comment": "Always",
                    "constant": true,
                    "content": "The harbour town of Wend sits by the sea.",
                    "position": 0
                },
                "1": {
                    "uid": 1,
                    "comment": "Tavern",
                    "key": ["lantern"],
                    "content": "The Brass Lantern tavern serves hot cider.",
                    "position": 0
                }
            }}),
        )
        .unwrap();
    let mut settings = taverne::store::settings::file::Settings::read(&data).unwrap();
    taverne::store::worlds::set_global(&mut settings, &["CacheLore".to_owned()]);
    settings.save(&data).unwrap();
    let mut revision = Value::from(lock_in_prompt_persona(&scene, revision).await);

    let mut cache_breaks = Vec::new();
    for text in [
        "Good evening.",
        "Meet me at the lantern.",
        "The weather is cold.",
        "Let us head home.",
    ] {
        let events = scene
            .reply(json!({"revision": revision, "text": text, "model": CLAUDE}))
            .await;
        revision = done(&events)["revision"].clone();
        cache_breaks.push(done(&events)["cache_break"].clone());
    }

    assert_eq!(
        cache_breaks,
        [Value::Null, Value::Null, Value::Null, Value::Null]
    );
    let bodies = scene.fake.bodies();
    let turn2 = plain(&bodies[1]);
    assert!(
        turn2.last().unwrap()["content"]
            .as_str()
            .unwrap()
            .contains("The Brass Lantern tavern serves hot cider."),
        "dynamic lore lands in the uncached tail: {turn2:?}"
    );
    assert!(
        turn2
            .iter()
            .any(|msg| msg["content"] == "The harbour town of Wend sits by the sea."),
        "static lore stays in worldInfoBefore: {turn2:?}"
    );
}

#[tokio::test]
async fn disabling_stabilize_prefix_keeps_triggered_entries_in_world_info_before() {
    let answers = vec![quick(&["One."], 0), quick(&["Two."], 0)];
    let (scene, revision) = Scene::new("reply-lore-cache-off", answers).await;
    let data = scene.fixture.data();
    taverne::store::worlds::Worlds::new(&data)
        .save(
            "CacheLore",
            &json!({"entries": {
                "1": {
                    "uid": 1,
                    "comment": "Tavern",
                    "key": ["lantern"],
                    "content": "The Brass Lantern tavern serves hot cider.",
                    "position": 0
                }
            }}),
        )
        .unwrap();
    let mut settings = taverne::store::settings::file::Settings::read(&data).unwrap();
    taverne::store::worlds::set_global(&mut settings, &["CacheLore".to_owned()]);
    settings.set(
        &["extension_settings", "taverne", "caching"],
        json!({"stabilizePrefix": false}),
    );
    settings.save(&data).unwrap();
    let rev = lock_in_prompt_persona(&scene, revision).await;

    let first = scene
        .reply(json!({"revision": rev, "text": "Good evening.", "model": CLAUDE}))
        .await;
    let rev2 = done(&first)["revision"].as_str().unwrap().to_owned();
    let second = scene
        .reply(json!({"revision": rev2, "text": "Meet me at the lantern.", "model": CLAUDE}))
        .await;

    assert_eq!(
        done(&second)["cache_break"]["now"],
        json!({"kind": "prompt", "identifier": "worldInfoBefore"})
    );
}

#[tokio::test]
async fn stabilize_prefix_keeps_depth_injections_and_volatile_macros_from_breaking_cache() {
    let answers = vec![
        quick(&["One."], 0),
        quick(&["Two."], 80),
        quick(&["Three."], 90),
        quick(&["Four."], 95),
    ];
    let (scene, revision) = Scene::new("reply-stabilize-all", answers).await;
    let data = scene.fixture.data();

    let path = data.file(Kind::OpenAiSettings, &["Default.json"]).unwrap();
    let mut preset: Value = serde_json::from_str(&scene.fixture.text(&path)).unwrap();
    for prompt in preset["prompts"].as_array_mut().unwrap() {
        if prompt["identifier"] == "main" {
            prompt["content"] = json!(
                "You are {{char}} at {{time}}, mood {{random::a::b::c::d::e::f::g::h::i::j::k::l}}."
            );
        }
        if prompt["identifier"] == "jailbreak" {
            prompt["content"] = json!("Stay in character.");
        }
    }
    std::fs::write(&path, preset.to_string()).unwrap();

    let characters = taverne::store::characters::Characters::new(data.clone());
    let mut card = characters.read(BEA).unwrap();
    card.card.extensions.depth_prompt.prompt = "Keep sentences crisp.".to_owned();
    card.card.extensions.depth_prompt.depth = 4;
    characters.edit(BEA, &card.card).unwrap();

    let (status, noted) = ask(
        scene.app.clone(),
        "PUT",
        &scene.path("/note"),
        Some(json!({
            "revision": revision,
            "prompt": "Foggy harbour night.",
            "interval": 1,
            "position": 1,
            "depth": 4,
            "role": 0
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{noted}");
    let mut rev = Value::from(noted["revision"].as_str().unwrap().to_owned());

    let mut cache_breaks = Vec::new();
    for text in ["First.", "Second.", "Third.", "Fourth."] {
        let events = scene
            .reply(json!({"revision": rev, "text": text, "model": CLAUDE}))
            .await;
        rev = done(&events)["revision"].clone();
        cache_breaks.push(done(&events)["cache_break"].clone());
    }

    assert_eq!(
        cache_breaks,
        [Value::Null, Value::Null, Value::Null, Value::Null]
    );
    let bodies = scene.fake.bodies();
    let first_messages = plain(&bodies[0]);
    let main0 = first_messages[0]["content"].clone();
    assert!(
        first_messages
            .iter()
            .take(first_messages.len() - 2)
            .any(|msg| msg["content"]
                == "A mathematician who writes \"notes\" on an engine.\nShe takes her time."),
        "moving AtDepth persona is promoted into the static prefix: {first_messages:?}"
    );
    for body in &bodies[1..] {
        assert_eq!(plain(body)[0]["content"], main0);
    }
    for pair in bodies.windows(2) {
        let (before, now) = (&pair[0], &pair[1]);
        let deepest = *marked(before).last().expect("a mark");
        assert_eq!(plain(now)[..=deepest], plain(before)[..=deepest]);
        assert!(marked(now).contains(&deepest), "{:?}", marked(now));
    }
}

#[tokio::test]
async fn stabilize_prefix_keeps_reasoning_and_depth_regex_from_mutating_cached_history() {
    let answers = vec![
        quick(&["<think>\nplan 1\n</think>\n\nReply 1 [OOC: drop]"], 0),
        quick(&["<think>\nplan 2\n</think>\n\nReply 2 [OOC: drop]"], 80),
        quick(&["<think>\nplan 3\n</think>\n\nReply 3 [OOC: drop]"], 90),
        quick(&["<think>\nplan 4\n</think>\n\nReply 4 [OOC: drop]"], 95),
    ];
    let (scene, revision) = Scene::new("reply-stabilize-reasoning-regex", answers).await;
    let data = scene.fixture.data();
    let mut settings = taverne::store::settings::file::Settings::read(&data).unwrap();
    settings.set(
        &["power_user", "reasoning"],
        json!({"auto_parse": true, "add_to_prompts": true, "max_additions": 3}),
    );
    settings.set(
        &["extension_settings", "regex"],
        json!([{
            "id": "strip-ooc",
            "scriptName": "Strip OOC",
            "findRegex": "\\s*\\[OOC:[^\\]]*\\]",
            "replaceString": "",
            "trimStrings": [],
            "placement": [2],
            "disabled": false,
            "markdownOnly": false,
            "promptOnly": true,
            "runOnEdit": false,
            "substituteRegex": 0,
            "minDepth": 4,
            "maxDepth": null
        }]),
    );
    settings.save(&data).unwrap();
    let mut rev = Value::from(lock_in_prompt_persona(&scene, revision).await);

    let mut cache_breaks = Vec::new();
    for text in ["First.", "Second.", "Third.", "Fourth."] {
        let events = scene
            .reply(json!({"revision": rev, "text": text, "model": CLAUDE}))
            .await;
        rev = done(&events)["revision"].clone();
        cache_breaks.push(done(&events)["cache_break"].clone());
    }

    assert_eq!(
        cache_breaks,
        [Value::Null, Value::Null, Value::Null, Value::Null]
    );
    let bodies = scene.fake.bodies();
    for pair in bodies.windows(2) {
        let (before, now) = (&pair[0], &pair[1]);
        let deepest = *marked(before).last().expect("a mark");
        assert_eq!(plain(now)[..=deepest], plain(before)[..=deepest]);
    }
}

#[tokio::test]
async fn static_lorebook_entries_are_not_evicted_by_dynamic_entries_under_budget() {
    let answers = vec![quick(&["One."], 0), quick(&["Two."], 80)];
    let (scene, revision) = Scene::new("reply-lore-static-budget", answers).await;
    let data = scene.fixture.data();
    let dynamic_text = "A dynamic rumour about the brass lantern at the harbour gate.";
    taverne::store::worlds::Worlds::new(&data)
        .save(
            "TightBook",
            &json!({"entries": {
                "0": {
                    "uid": 0,
                    "comment": "Static",
                    "constant": true,
                    "order": 10,
                    "content": "Wend is a harbour town.",
                    "position": 0
                },
                "1": {
                    "uid": 1,
                    "comment": "Dynamic",
                    "key": ["lantern"],
                    "order": 200,
                    "content": dynamic_text,
                    "position": 0
                }
            }}),
        )
        .unwrap();
    let mut settings = taverne::store::settings::file::Settings::read(&data).unwrap();
    taverne::store::worlds::set_global(&mut settings, &["TightBook".to_owned()]);
    settings.set(&["world_info_settings", "world_info_budget_cap"], json!(16));
    settings.save(&data).unwrap();
    let rev = lock_in_prompt_persona(&scene, revision).await;

    let first = scene
        .reply(json!({"revision": rev, "text": "Evening.", "model": CLAUDE}))
        .await;
    let rev2 = done(&first)["revision"].as_str().unwrap().to_owned();
    let second = scene
        .reply(json!({"revision": rev2, "text": "Tell me about the lantern.", "model": CLAUDE}))
        .await;

    assert_eq!(done(&second)["cache_break"], Value::Null);
    let bodies = scene.fake.bodies();
    assert!(
        plain(&bodies[1])
            .iter()
            .any(|msg| msg["content"] == "Wend is a harbour town."),
        "static lore survives tight world info budget: {:?}",
        plain(&bodies[1])
    );
}

#[tokio::test]
async fn stabilize_prefix_pins_dialogue_examples_ahead_of_chat_history() {
    let answers = vec![quick(&["One."], 0), quick(&["Two."], 80)];
    let (scene, revision) = Scene::new("reply-stabilize-examples", answers).await;
    let data = scene.fixture.data();

    let characters = taverne::store::characters::Characters::new(data.clone());
    let mut card = characters.read(BEA).unwrap();
    card.card.mes_example = "<START>\n{{user}}: How is the sea?\n{{char}}: Calm today.".to_owned();
    characters.edit(BEA, &card.card).unwrap();

    let path = data.file(Kind::OpenAiSettings, &["Default.json"]).unwrap();
    let mut preset: Value = serde_json::from_str(&scene.fixture.text(&path)).unwrap();
    preset["openai_max_context"] = json!(180);
    preset["openai_max_tokens"] = json!(40);
    std::fs::write(&path, preset.to_string()).unwrap();

    let rev = lock_in_prompt_persona(&scene, revision).await;
    let first = scene
        .reply(json!({"revision": rev, "text": "Hello there.", "model": CLAUDE}))
        .await;
    let rev2 = done(&first)["revision"].as_str().unwrap().to_owned();
    let long =
        "Tell me every single detail about the harbour and the ships and the tide. ".repeat(6);
    let second = scene
        .reply(json!({"revision": rev2, "text": long, "model": CLAUDE}))
        .await;

    assert_eq!(done(&second)["cache_break"], Value::Null);
    let bodies = scene.fake.bodies();
    assert!(
        plain(&bodies[1])
            .iter()
            .any(|msg| msg["content"] == "Calm today."),
        "dialogue examples stay pinned ahead of chat history under tight budget: {:?}",
        plain(&bodies[1])
    );
}

#[tokio::test]
async fn stabilize_prefix_runs_card_macro_side_effects_only_once() {
    let answers = vec![quick(&["One."], 0), quick(&["Two."], 80)];
    let (scene, revision) = Scene::new("reply-stabilize-macro-once", answers).await;
    let data = scene.fixture.data();

    let characters = taverne::store::characters::Characters::new(data.clone());
    let mut card = characters.read(BEA).unwrap();
    card.card.description = "Visit {{incvar::visits}}.".to_owned();
    characters.edit(BEA, &card.card).unwrap();

    let rev = lock_in_prompt_persona(&scene, revision).await;
    let first = scene
        .reply(json!({"revision": rev, "text": "Hello.", "model": CLAUDE}))
        .await;
    assert_eq!(
        scene.file().header().unwrap().variables().unwrap()["visits"],
        json!(1)
    );
    let rev2 = done(&first)["revision"].as_str().unwrap().to_owned();
    scene
        .reply(json!({"revision": rev2, "text": "Again.", "model": CLAUDE}))
        .await;
    assert_eq!(
        scene.file().header().unwrap().variables().unwrap()["visits"],
        json!(2)
    );
}

#[tokio::test]
async fn stabilize_prefix_defers_dynamic_example_lore_out_of_cached_prefix() {
    let answers = vec![quick(&["One."], 0), quick(&["Two."], 80)];
    let (scene, revision) = Scene::new("reply-stabilize-em-lore", answers).await;
    let data = scene.fixture.data();

    let characters = taverne::store::characters::Characters::new(data.clone());
    let mut card = characters.read(BEA).unwrap();
    card.card.mes_example = "<START>\n{{user}}: Hi?\n{{char}}: Welcome.".to_owned();
    characters.edit(BEA, &card.card).unwrap();

    taverne::store::worlds::Worlds::new(&data)
        .save(
            "ExampleLore",
            &json!({"entries": {
                "0": {
                    "uid": 0,
                    "comment": "Before examples",
                    "key": ["lantern"],
                    "content": "Lantern lore near examples.",
                    "position": 5
                }
            }}),
        )
        .unwrap();
    let mut settings = taverne::store::settings::file::Settings::read(&data).unwrap();
    taverne::store::worlds::set_global(&mut settings, &["ExampleLore".to_owned()]);
    settings.save(&data).unwrap();

    let rev = lock_in_prompt_persona(&scene, revision).await;
    let first = scene
        .reply(json!({"revision": rev, "text": "Evening.", "model": CLAUDE}))
        .await;
    let rev2 = done(&first)["revision"].as_str().unwrap().to_owned();
    let second = scene
        .reply(json!({"revision": rev2, "text": "Light the lantern.", "model": CLAUDE}))
        .await;

    assert_eq!(done(&second)["cache_break"], Value::Null);
    let bodies = scene.fake.bodies();
    assert!(
        plain(&bodies[1]).last().unwrap()["content"]
            .as_str()
            .unwrap()
            .contains("Lantern lore near examples."),
        "dynamic em_top lore lands in the uncached tail: {:?}",
        plain(&bodies[1])
    );
}

#[tokio::test]
async fn stabilize_prefix_does_not_promote_persona_when_preset_omits_marker() {
    let (scene, revision) = Scene::new("reply-stabilize-missing-persona-marker", vec![]).await;
    let data = scene.fixture.data();

    let path = data.file(Kind::OpenAiSettings, &["Default.json"]).unwrap();
    let mut preset: Value = serde_json::from_str(&scene.fixture.text(&path)).unwrap();
    for group in preset["prompt_order"].as_array_mut().unwrap() {
        group["order"]
            .as_array_mut()
            .unwrap()
            .retain(|entry| entry["identifier"] != "personaDescription");
    }
    for prompt in preset["prompts"].as_array_mut().unwrap() {
        if prompt["identifier"] == "jailbreak" {
            prompt["content"] = json!("Stay in character.");
        }
    }
    std::fs::write(&path, preset.to_string()).unwrap();

    let (status, prompt) = ask(
        scene.app.clone(),
        "POST",
        &scene.path("/reply/prompt"),
        Some(json!({"revision": revision, "text": "Hello.", "model": CLAUDE})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{prompt}");
    let shown = prompt["messages"].as_array().unwrap();
    assert!(
        shown
            .iter()
            .all(|msg| msg["source"]
                != json!({"kind": "prompt", "identifier": "personaDescription"})),
        "omitted personaDescription marker must not be appended after history: {shown:?}"
    );
    assert_eq!(
        shown.last().unwrap()["source"],
        json!({"kind": "prompt", "identifier": "jailbreak"})
    );
}
