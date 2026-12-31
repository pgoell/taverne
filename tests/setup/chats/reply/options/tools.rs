use serde_json::{Value, json};
use taverne::format::chat::Header;
use taverne::store::data_dir::Kind;
use taverne::store::settings::file::Settings;

use super::super::fake::{Answer, Fake, data};
use super::super::{MODEL, QUICK, Scene, done, quick};

/// Turns the preset's `function_calling` on.
fn offer_tools(scene: &Scene) {
    let path = scene
        .fixture
        .data()
        .file(Kind::OpenAiSettings, &["Default.json"])
        .unwrap();
    let mut preset: Value = serde_json::from_str(&scene.fixture.text(&path)).unwrap();
    preset["function_calling"] = json!(true);
    std::fs::write(&path, preset.to_string()).unwrap();
}

/// Lists an HTTP tool named `weather` in the settings, served at `base`.
fn weather_at(scene: &Scene, base: &str) {
    let data = scene.fixture.data();
    let mut settings = Settings::read(&data).unwrap();
    settings.set(
        &["extension_settings", "taverne", "tools"],
        json!([{
            "name": "weather",
            "displayName": "Weather",
            "description": "The weather in a city.",
            "parameters": {"type": "object", "properties": {"city": {"type": "string"}}},
            "url": format!("{base}/weather"),
        }]),
    );
    settings.save(&data).unwrap();
}

/// A reply that calls tools, each `(id, name, arguments)`, its arguments
/// split over two chunks as a model streams them.
fn calling(calls: &[(&str, &str, &str)]) -> Answer {
    let delta =
        |calls: Value| data(&json!({"choices": [{"index": 0, "delta": {"tool_calls": calls}}]}));
    let heads = calls
        .iter()
        .enumerate()
        .map(|(index, (id, name, arguments))| {
            let half = arguments.len() / 2;
            json!({"index": index, "id": id, "type": "function",
                "function": {"name": name, "arguments": &arguments[..half]}})
        })
        .collect();
    let tails = calls
        .iter()
        .enumerate()
        .map(|(index, (_, _, arguments))| {
            json!({"index": index, "function": {"arguments": &arguments[arguments.len() / 2..]}})
        })
        .collect();
    Answer::Stream {
        pieces: vec![
            delta(Value::Array(heads)),
            delta(Value::Array(tails)),
            data(&json!({
                "choices": [{"index": 0, "delta": {}, "finish_reason": "tool_calls"}],
                "usage": {"prompt_tokens": 100, "completion_tokens": 10},
            })),
            "data: [DONE]\n\n".to_owned(),
        ],
        pause: QUICK,
    }
}

fn named<'a>(events: &'a [(String, Value)], name: &str) -> Vec<&'a Value> {
    events
        .iter()
        .filter(|(event, _)| event == name)
        .map(|(_, data)| data)
        .collect()
}

/// The one message that keeps tool calls, as the chat file holds it.
fn kept_calls(scene: &Scene) -> Value {
    let file = scene.file();
    let mut kept = file
        .lines()
        .iter()
        .filter(|line| line["extra"].get("tool_invocations").is_some());
    let found = kept.next().expect("a message keeps the calls").clone();
    assert!(kept.next().is_none());
    found
}

fn messages(body: &Value) -> Vec<Value> {
    body["messages"].as_array().unwrap().clone()
}

#[tokio::test]
async fn no_tool_is_offered_unless_the_preset_turns_tool_calls_on() {
    let (scene, revision) = Scene::new("reply-tools-off", vec![quick(&["Hi."], 0)]).await;
    let _events = scene
        .reply(json!({"revision": revision, "text": "Roll for me.", "model": MODEL}))
        .await;
    let sent = &scene.fake.bodies()[0];
    assert_eq!(sent.get("tools"), None);
    assert_eq!(sent.get("tool_choice"), None);
}

#[tokio::test]
async fn a_call_runs_is_kept_as_sillytavern_keeps_it_and_goes_back_next_turn() {
    let answers = vec![
        calling(&[("call_1", "roll_dice", r#"{"formula":"2d6"}"#)]),
        quick(&["Lucky you."], 0),
        quick(&["Again?"], 0),
        quick(&["Once more?"], 0),
    ];
    let (scene, revision) = Scene::new("reply-tools-one", answers).await;
    offer_tools(&scene);

    let events = scene
        .reply(json!({"revision": revision, "text": "Roll for me.", "model": MODEL}))
        .await;

    let bodies = scene.fake.bodies();
    assert_eq!(bodies[0]["tool_choice"], "auto");
    assert_eq!(bodies[0]["tools"][0]["type"], "function");
    assert_eq!(bodies[0]["tools"][0]["function"]["name"], "roll_dice");
    let called = named(&events, "tools");
    assert_eq!(called.len(), 1);
    assert_eq!(called[0]["index"], 2);
    assert_eq!(called[0]["failed"], json!([]));

    let kept = kept_calls(&scene);
    let keys: Vec<&str> = kept
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        [
            "name",
            "is_user",
            "is_system",
            "send_date",
            "mes",
            "extra",
            "force_avatar"
        ]
    );
    assert_eq!(kept["name"], "SillyTavern System");
    assert_eq!(kept["is_system"], true);
    assert_eq!(kept["force_avatar"], "img/five.png");
    assert_eq!(kept["extra"]["isSmallSys"], true);
    let invocation = &kept["extra"]["tool_invocations"][0];
    let keys: Vec<&str> = invocation
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(keys, ["id", "displayName", "name", "parameters", "result"]);
    assert_eq!(invocation["id"], "call_1");
    assert_eq!(invocation["name"], "roll_dice");
    assert_eq!(invocation["parameters"], r#"{"formula":"2d6"}"#);
    let result = invocation["result"].as_str().unwrap();
    let total: i64 = result.strip_prefix("2d6: ").unwrap().parse().unwrap();
    assert!((2..=12).contains(&total), "{result}");
    let mes = kept["mes"].as_str().unwrap();
    assert!(
        mes.starts_with("<details><summary>Tool calls: Roll the dice</summary><pre><code class=\"language-json\">[\n  {\n    \"id\": \"call_1\","),
        "{mes}"
    );
    assert!(
        mes.contains("\"parameters\": {\n      \"formula\": \"2d6\"\n    },"),
        "{mes}"
    );

    assert_eq!(done(&events)["index"], 3);
    assert_eq!(scene.texts()[3], "Lucky you.");
    assert_eq!(
        done(&events)["usage"],
        json!({"prompt": 220, "cached": 0, "completion": 19})
    );
    assert_eq!(done(&events)["message"]["extra"]["token_count"], 9);
    let call_and_result = json!([
        {"role": "assistant", "tool_calls": [{
            "id": "call_1",
            "type": "function",
            "function": {"name": "roll_dice", "arguments": r#"{"formula":"2d6"}"#},
        }]},
        {"role": "tool", "content": result, "tool_call_id": "call_1"},
    ]);
    let asked_again = messages(&bodies[1]);
    assert_eq!(json!(asked_again[asked_again.len() - 2..]), call_and_result);

    let revision = done(&events)["revision"].clone();
    let thanked = scene
        .reply(json!({"revision": revision, "text": "Thanks.", "model": MODEL}))
        .await;
    let next_turn = messages(&scene.fake.bodies()[2]);
    let at = next_turn
        .iter()
        .position(|message| message.get("tool_calls").is_some())
        .expect("the calls go back");
    assert_eq!(json!(next_turn[at..at + 2]), call_and_result);
    assert_eq!(next_turn[at + 2]["content"], "Lucky you.");

    let swipe = json!({"revision": done(&thanked)["revision"], "kind": "swipe", "model": MODEL});
    let swiped_events = scene.reply(swipe).await;
    assert_eq!(done(&swiped_events)["finish"], "stop");
    let swiped = &scene.fake.bodies()[3];
    assert_eq!(swiped["tools"], bodies[0]["tools"]);
    assert_eq!(swiped["tool_choice"], "none");
    assert!(
        messages(swiped)
            .iter()
            .any(|message| message.get("tool_calls").is_some())
    );
}

#[tokio::test]
async fn two_calls_in_one_reply_run_in_order_and_go_back_together() {
    let tool = Fake::start(vec![Answer::Body(200, "Sunny, 21 degrees.".to_owned())]).await;
    let answers = vec![
        calling(&[
            ("call_1", "roll_dice", r#"{"formula":"d20"}"#),
            ("call_2", "weather", r#"{"city":"Bonn"}"#),
        ]),
        quick(&["A fine day for it."], 0),
    ];
    let (scene, revision) = Scene::new("reply-tools-two", answers).await;
    offer_tools(&scene);
    weather_at(&scene, &tool.base);

    let events = scene
        .reply(json!({"revision": revision, "text": "Roll, then the weather.", "model": MODEL}))
        .await;

    let first = scene.fake.bodies()[0].clone();
    let offered: Vec<&Value> = first["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| &tool["function"]["name"])
        .collect();
    assert_eq!(offered, [&json!("roll_dice"), &json!("weather")]);
    assert_eq!(tool.bodies(), [json!({"city": "Bonn"})]);
    let asked_again = messages(&scene.fake.bodies()[1]);
    let tail = &asked_again[asked_again.len() - 3..];
    let ids: Vec<&Value> = tail[0]["tool_calls"]
        .as_array()
        .unwrap()
        .iter()
        .map(|call| &call["id"])
        .collect();
    assert_eq!(ids, [&json!("call_1"), &json!("call_2")]);
    assert_eq!(tail[1]["tool_call_id"], "call_1");
    assert_eq!(tail[2]["tool_call_id"], "call_2");
    assert_eq!(tail[2]["content"], "Sunny, 21 degrees.");
    let kept = kept_calls(&scene);
    assert_eq!(
        kept["extra"]["tool_invocations"][1]["displayName"],
        "Weather"
    );
    assert!(
        kept["mes"]
            .as_str()
            .unwrap()
            .starts_with("<details><summary>Tool calls: Roll the dice, Weather</summary>")
    );
    assert_eq!(done(&events)["message"]["mes"], "A fine day for it.");
}

#[tokio::test]
async fn a_tool_that_fails_answers_the_model_with_its_error() {
    let answers = vec![
        calling(&[
            ("call_1", "roll_dice", r#"{"formula":"lots"}"#),
            ("call_2", "summon", "{}"),
        ]),
        quick(&["The dice slipped."], 0),
    ];
    let (scene, revision) = Scene::new("reply-tools-error", answers).await;
    offer_tools(&scene);

    let events = scene
        .reply(json!({"revision": revision, "text": "Roll for me.", "model": MODEL}))
        .await;

    let failed = &named(&events, "tools")[0]["failed"];
    assert_eq!(failed[0]["id"], "call_1");
    assert_eq!(
        failed[0]["error"],
        "lots is not a dice formula, such as 2d6+1"
    );
    assert_eq!(failed[1]["error"], "no tool is named summon");
    let asked_again = messages(&scene.fake.bodies()[1]);
    let tail = &asked_again[asked_again.len() - 2..];
    assert_eq!(
        tail[0]["content"],
        "Error: lots is not a dice formula, such as 2d6+1"
    );
    assert_eq!(tail[1]["content"], "Error: no tool is named summon");
    let kept = kept_calls(&scene);
    assert_eq!(
        kept["extra"]["tool_invocations"][1]["result"],
        "Error: no tool is named summon"
    );
    assert_eq!(done(&events)["finish"], "stop");
    assert_eq!(scene.texts()[3], "The dice slipped.");
}

#[tokio::test]
async fn after_five_rounds_of_calls_the_model_is_asked_without_tools() {
    let mut answers: Vec<Answer> = (1..=5)
        .map(|round| {
            let id = format!("call_{round}");
            calling(&[(id.as_str(), "roll_dice", r#"{"formula":"d6"}"#)])
        })
        .collect();
    answers.push(quick(&["Enough rolling."], 0));
    let (scene, revision) = Scene::new("reply-tools-limit", answers).await;
    offer_tools(&scene);

    let events = scene
        .reply(json!({"revision": revision, "text": "Roll forever.", "model": MODEL}))
        .await;

    let bodies = scene.fake.bodies();
    assert_eq!(bodies.len(), 6);
    for body in &bodies[..5] {
        assert!(body["tools"].is_array());
    }
    assert_eq!(bodies[5]["tools"], bodies[0]["tools"]);
    assert_eq!(bodies[5]["tool_choice"], "none");
    assert_eq!(named(&events, "tools").len(), 5);
    let texts = scene.texts();
    assert_eq!(texts.len(), 8);
    assert_eq!(texts[7], "Enough rolling.");
    assert_eq!(done(&events)["index"], 7);
}

#[tokio::test]
async fn the_model_calls_a_tool_a_script_registered_and_its_closure_answers() {
    let answers = vec![
        calling(&[("call_1", "shout", r#"{"message":"hello"}"#)]),
        quick(&["Said it."], 0),
    ];
    let (scene, revision) = Scene::new("reply-tools-scripted", answers).await;
    offer_tools(&scene);
    let registered = scene
        .script(concat!(
            r#"/let key=schema {"type":"object","properties":{"message":{"type":"string"}}} |"#,
            r#" /tools-register name=shout displayName=Shout description="Says a thing louder.""#,
            r#" parameters={{var::schema}} {: /pass {{var::arg.message}}! :}"#,
        ))
        .await;
    assert_eq!(
        registered.last().expect("an event").0,
        "done",
        "{registered:?}"
    );

    let events = scene
        .reply(json!({"revision": revision, "text": "Say hello.", "model": MODEL}))
        .await;

    let offered = scene.fake.bodies()[0]["tools"].clone();
    let names: Vec<&str> = offered
        .as_array()
        .expect("the request offers tools")
        .iter()
        .map(|tool| tool["function"]["name"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(names, ["roll_dice", "shout"]);
    assert_eq!(
        offered[1]["function"]["parameters"],
        json!({"type": "object", "properties": {"message": {"type": "string"}}})
    );
    assert_eq!(named(&events, "tools")[0]["failed"], json!([]));
    let invocation = &kept_calls(&scene)["extra"]["tool_invocations"][0];
    assert_eq!(invocation["name"], "shout");
    assert_eq!(invocation["displayName"], "Shout");
    assert_eq!(invocation["result"], "hello!");
    assert_eq!(scene.texts().last().expect("a reply"), "Said it.");
}

#[tokio::test]
async fn a_tool_a_script_unregistered_is_no_longer_offered() {
    let (scene, revision) = Scene::new("reply-tools-gone", vec![quick(&["Hi."], 0)]).await;
    offer_tools(&scene);
    scene
        .script(concat!(
            r#"/tools-register name=shout description="Says a thing louder.""#,
            r#" parameters={"type":"object"} {: /pass :} |"#,
            r#" /tools-unregister shout"#,
        ))
        .await;

    let _events = scene
        .reply(json!({"revision": revision, "text": "Say hello.", "model": MODEL}))
        .await;

    let offered = scene.fake.bodies()[0]["tools"].clone();
    assert_eq!(offered.as_array().expect("tools").len(), 1);
    assert_eq!(offered[0]["function"]["name"], "roll_dice");
}

#[tokio::test]
async fn a_closure_that_writes_the_chat_keeps_its_write_and_the_round() {
    let answers = vec![calling(&[("call_1", "note", "{}")]), quick(&["Noted."], 0)];
    let (scene, revision) = Scene::new("reply-tools-writes", answers).await;
    offer_tools(&scene);
    scene
        .script(concat!(
            r#"/tools-register name=note description="Keeps a note.""#,
            r#" parameters={"type":"object"} {: /setvar key=n 1 | /pass ok :}"#,
        ))
        .await;

    let events = scene
        .reply(json!({"revision": revision, "text": "Make a note.", "model": MODEL}))
        .await;

    assert_eq!(named(&events, "tools")[0]["failed"], json!([]));
    assert_eq!(
        kept_calls(&scene)["extra"]["tool_invocations"][0]["result"],
        "ok"
    );
    assert_eq!(scene.texts().last().expect("a reply"), "Noted.");
    let kept = scene.file().header().and_then(Header::variables).cloned();
    assert_eq!(kept.map(Value::Object), Some(json!({"n": "1"})));
}

#[tokio::test]
async fn tool_call_rounds_do_not_double_count_cost_in_chat_total() {
    let tool_round = |text: Option<&str>, cost: f64| {
        let mut pieces = Vec::new();
        if let Some(text) = text {
            pieces.push(data(&json!({"choices": [{"delta": {"content": text}}]})));
        }
        pieces.push(data(&json!({
            "choices": [{"delta": {"tool_calls": [{
                "index": 0,
                "id": "call_1",
                "type": "function",
                "function": {"name": "roll_dice", "arguments": r#"{"formula":"1d6"}"#},
            }]}}]
        })));
        pieces.push(data(&json!({
            "choices": [{"delta": {}, "finish_reason": "tool_calls"}],
            "usage": {"prompt_tokens": 100, "completion_tokens": 10, "cost": cost},
        })));
        pieces.push("data: [DONE]\n\n".to_owned());
        Answer::Stream {
            pieces,
            pause: std::time::Duration::ZERO,
        }
    };
    let final_round = |text: &str, cost: f64| Answer::Stream {
        pieces: vec![
            data(&json!({"choices": [{"delta": {"content": text}}]})),
            data(&json!({
                "choices": [{"delta": {}, "finish_reason": "stop"}],
                "usage": {"prompt_tokens": 120, "completion_tokens": 9, "cost": cost},
            })),
            "data: [DONE]\n\n".to_owned(),
        ],
        pause: std::time::Duration::ZERO,
    };

    let (scene, revision) = Scene::new(
        "reply-tools-cost",
        vec![
            tool_round(Some("Let me check."), 0.01),
            final_round("Rolled.", 0.02),
            tool_round(None, 0.01),
            final_round("Silent roll.", 0.02),
        ],
    )
    .await;
    offer_tools(&scene);

    let first = scene
        .reply(json!({"revision": revision, "text": "Roll.", "model": MODEL}))
        .await;
    let first_done = done(&first);
    assert!((first_done["usage"]["cost"].as_f64().unwrap() - 0.03).abs() < 1e-9);
    assert!(
        (first_done["message"]["extra"]["usage"]["cost"]
            .as_f64()
            .unwrap()
            - 0.02)
            .abs()
            < 1e-9
    );

    let (status, page) = crate::ask(scene.app.clone(), "GET", &scene.path(""), None).await;
    assert_eq!(status, axum::http::StatusCode::OK);
    let total = page["total_cost"].as_f64().expect("total_cost");
    assert!((total - 0.03).abs() < 1e-9, "got {total}");

    let second = scene
        .reply(json!({"revision": first_done["revision"], "text": "Again.", "model": MODEL}))
        .await;
    let second_done = done(&second);
    assert!(
        (second_done["message"]["extra"]["usage"]["cost"]
            .as_f64()
            .unwrap()
            - 0.03)
            .abs()
            < 1e-9
    );

    let (_, page) = crate::ask(scene.app.clone(), "GET", &scene.path(""), None).await;
    let total = page["total_cost"].as_f64().expect("total_cost");
    assert!((total - 0.06).abs() < 1e-9, "got {total}");
}
