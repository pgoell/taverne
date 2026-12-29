use axum::http::StatusCode;
use serde_json::{Value, json};
use taverne::store::data_dir::Kind;

use super::{MODEL, Scene, done, quick, streamed};
use crate::ask;

/// The messages the fake model was sent the `nth` time it was asked.
fn sent(scene: &Scene, nth: usize) -> Vec<Value> {
    scene.fake.bodies()[nth]["messages"]
        .as_array()
        .unwrap()
        .clone()
}

/// Sets one field of the preset the chat replies with.
fn preset_field(scene: &Scene, key: &str, value: Value) {
    let path = scene
        .fixture
        .data()
        .file(Kind::OpenAiSettings, &["Default.json"])
        .unwrap();
    let mut preset: Value = serde_json::from_str(&scene.fixture.text(&path)).unwrap();
    preset[key] = value;
    std::fs::write(&path, preset.to_string()).unwrap();
}

#[tokio::test]
async fn an_impersonation_hands_back_the_users_next_message_and_keeps_none_of_it() {
    let (scene, revision) =
        Scene::new("reply-impersonate", vec![quick(&["Hi", ", Bea. "], 0)]).await;

    let events = scene
        .reply(json!({"revision": revision, "kind": "impersonate", "model": MODEL}))
        .await;

    assert_eq!(streamed(&events), "Hi, Bea. ");
    assert!(events.iter().all(|(name, _)| name != "saved"));
    let done = done(&events);
    assert_eq!(done["finish"], "stop");
    assert_eq!(done["text"], "Hi, Bea.");
    assert_eq!(done["index"], Value::Null);
    assert_eq!(done["message"], Value::Null);
    assert_eq!(
        done["revision"],
        json!(revision),
        "the chat file is as it was"
    );
    assert_eq!(scene.texts(), ["Hello, Ada Lovelace."]);
    let asked = sent(&scene, 0);
    let last = asked.last().unwrap();
    assert_eq!(last["role"], "system");
    let prompt = last["content"].as_str().unwrap();
    assert!(
        prompt.starts_with("[Write your next reply from the point of view of Ada Lovelace,"),
        "{prompt}"
    );
}

#[tokio::test]
async fn a_quiet_reply_answers_the_instruction_last_and_keeps_neither() {
    let (scene, revision) =
        Scene::new("reply-quiet", vec![quick(&["Bea greets ", "{{user}}."], 0)]).await;
    let asked = json!({
        "revision": revision,
        "kind": "quiet",
        "text": "Sum up the chat with {{char}} in one line.",
        "model": MODEL,
    });

    let (status, prompt) = ask(
        scene.app.clone(),
        "POST",
        &scene.path("/reply/prompt"),
        Some(asked.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{prompt}");
    let shown = prompt["messages"].as_array().unwrap();
    assert_eq!(
        shown.last().unwrap()["source"],
        json!({"kind": "quiet_prompt"})
    );
    let events = scene.reply(asked).await;

    let done = done(&events);
    assert_eq!(done["text"], "Bea greets {{user}}.");
    assert_eq!(done["index"], Value::Null);
    assert_eq!(done["revision"], json!(revision));
    assert_eq!(scene.texts(), ["Hello, Ada Lovelace."]);
    let asked = sent(&scene, 0);
    assert_eq!(
        asked.last().unwrap(),
        &json!({"role": "system", "content": "Sum up the chat with Bea in one line."})
    );
    assert_eq!(asked[asked.len() - 2]["content"], "Hello, Ada Lovelace.");
}

#[tokio::test]
async fn a_quiet_reply_with_no_instruction_is_refused() {
    let (scene, revision) = Scene::new("reply-quiet-empty", vec![]).await;

    let (status, _) = ask(
        scene.app.clone(),
        "POST",
        &scene.path("/reply"),
        Some(json!({"revision": revision, "kind": "quiet", "text": " ", "model": MODEL})),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(scene.fake.bodies().is_empty());
}

#[tokio::test]
async fn an_impersonation_is_prefilled_as_the_user_and_a_quiet_reply_not_at_all() {
    let answers = vec![quick(&["Me."], 0), quick(&["Summed."], 0)];
    let (scene, revision) = Scene::new("reply-aside-prefill", answers).await;
    preset_field(&scene, "assistant_prefill", json!("Bea:"));
    preset_field(&scene, "assistant_impersonation", json!("User:"));

    let impersonated = scene
        .reply(json!({"revision": revision, "kind": "impersonate", "model": MODEL}))
        .await;
    scene
        .reply(json!({"revision": revision, "kind": "quiet", "text": "Sum up.", "model": MODEL}))
        .await;

    assert_eq!(done(&impersonated)["text"], "Me.");
    let impersonating = sent(&scene, 0);
    assert_eq!(
        impersonating.last().unwrap(),
        &json!({"role": "assistant", "content": "User:"})
    );
    let quiet = sent(&scene, 1);
    assert_eq!(quiet.last().unwrap()["content"], "Sum up.");
    assert_eq!(scene.texts(), ["Hello, Ada Lovelace."]);
}

#[tokio::test]
async fn a_continued_message_takes_the_presets_postfix_before_the_new_text() {
    let answers = vec![quick(&["more."], 0), quick(&["Last."], 0)];
    let (scene, revision) = Scene::new("reply-continue-postfix", answers).await;
    preset_field(&scene, "continue_postfix", json!("\n"));

    let continued = scene
        .reply(json!({"revision": revision, "kind": "continue", "model": MODEL}))
        .await;
    assert_eq!(scene.texts(), ["Hello, Ada Lovelace.\nmore."]);

    preset_field(&scene, "continue_postfix", json!(""));
    let revision = done(&continued)["revision"].clone();
    scene
        .reply(json!({"revision": revision, "kind": "continue", "model": MODEL}))
        .await;
    assert_eq!(scene.texts(), ["Hello, Ada Lovelace.\nmore.Last."]);
}

/// The events of `GET /api/events` read so far, once `done` holds of them.
async fn changes_until(
    body: &mut axum::body::BodyDataStream,
    done: impl Fn(&[Value]) -> bool,
) -> Vec<Value> {
    use futures_util::StreamExt;
    let mut held = String::new();
    let mut found = Vec::new();
    loop {
        while let Some(end) = held.find("\n\n") {
            let block: String = held.drain(..end + 2).collect();
            let data = block.lines().find_map(|line| line.strip_prefix("data: "));
            if let Some(data) = data {
                found.push(serde_json::from_str(data).unwrap());
                if done(&found) {
                    return found;
                }
            }
        }
        let chunk = tokio::time::timeout(std::time::Duration::from_secs(10), body.next())
            .await
            .expect("a change in time")
            .expect("the feed goes on")
            .unwrap();
        held.push_str(std::str::from_utf8(&chunk).unwrap());
    }
}

#[tokio::test]
async fn other_devices_see_the_reply_arrive_and_land_in_the_chat() {
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;

    let (scene, revision) = Scene::new("reply-feed", vec![quick(&["Hello", " again."], 0)]).await;
    let feed = scene
        .app
        .clone()
        .oneshot(Request::get("/api/events").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let mut body = feed.into_body().into_data_stream();

    let events = scene
        .reply(json!({"revision": revision, "text": "Hi, Bea.", "model": MODEL}))
        .await;

    let revision = done(&events)["revision"].clone();
    let saved = |change: &Value| change["kind"] == "chat" && change["revision"] == revision;
    let seen = changes_until(&mut body, |seen| {
        seen.iter().any(|change| change["kind"] == "replied") && seen.iter().any(saved)
    })
    .await;
    let replying = seen
        .iter()
        .find(|change| change["kind"] == "replying")
        .expect("the reply is sent as it arrives");
    assert_eq!(replying["card"], "Bea");
    assert_eq!(replying["chat"], scene.chat.as_str());
    assert_eq!(replying["speaker"], "Bea");
    let text = replying["text"].as_str().unwrap();
    assert!(
        !text.is_empty() && "Hello again.".starts_with(text),
        "{text}"
    );
    let saved = seen.iter().find(|change| saved(change)).unwrap();
    assert_eq!(saved["card"], "Bea");
    assert_eq!(saved["chat"], scene.chat.as_str());
}

#[tokio::test]
async fn an_impersonation_is_nobody_elses_to_see() {
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;

    let (scene, revision) = Scene::new("reply-feed-quiet", vec![quick(&["Hi."], 0)]).await;
    let feed = scene
        .app
        .clone()
        .oneshot(Request::get("/api/events").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let mut body = feed.into_body().into_data_stream();

    scene
        .reply(json!({"revision": revision, "kind": "impersonate", "model": MODEL}))
        .await;
    std::fs::write(
        scene
            .fixture
            .data()
            .file(Kind::Worlds, &["Marker.json"])
            .unwrap(),
        "{\"entries\":{}}",
    )
    .unwrap();

    let seen = changes_until(&mut body, |seen| {
        seen.last().is_some_and(|change| change["kind"] == "world")
    })
    .await;
    assert!(
        seen.iter()
            .all(|change| change["kind"] != "replying" && change["kind"] != "replied"),
        "{seen:?}"
    );
}

#[tokio::test]
async fn a_greeting_the_file_still_holds_raw_is_sent_as_shown_and_kept_resolved() {
    let (scene, _) = Scene::new("reply-raw-greeting", vec![quick(&["Hi."], 0)]).await;
    let path = scene
        .fixture
        .data()
        .file(Kind::Chats, &[super::BEA, &format!("{}.jsonl", scene.chat)])
        .unwrap();
    let held = scene.fixture.text(&path);
    let raw = held.replace(
        "Hello, Ada Lovelace.",
        "Hello, {{user}}. You roll {{random::1::2::3::4::5::6::7::8::9::10::11::12::13::14::15::16::17::18::19::20::21::22::23::24::25::26::27::28::29::30::31::32::33::34::35::36::37::38::39::40::41::42::43::44::45::46::47::48::49::50::51::52::53::54::55::56::57::58::59::60::61::62::63::64::65::66::67::68::69::70::71::72::73::74::75::76::77::78::79::80::81::82::83::84::85::86::87::88::89::90::91::92::93::94::95::96::97::98::99::100}}.",
    );
    scene
        .fixture
        .data()
        .write(&path, &mut raw.as_bytes())
        .unwrap();
    let (status, page) = crate::get(scene.app.clone(), &scene.path("")).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let shown = page["messages"][0]["mes"].as_str().unwrap().to_owned();
    assert!(
        shown.starts_with("Hello, Ada Lovelace. You roll "),
        "{shown}"
    );

    let events = scene
        .reply(json!({"revision": page["revision"], "text": "Hi.", "model": MODEL}))
        .await;

    assert_eq!(done(&events)["finish"], "stop");
    let asked = sent(&scene, 0);
    assert!(
        asked
            .iter()
            .any(|message| message["content"] == shown.as_str()),
        "the model was not sent the greeting as shown: {asked:?}"
    );
    assert_eq!(scene.texts()[0], shown);
}

#[tokio::test]
async fn saved_ai_replies_repair_markup_while_quiet_and_impersonate_stay_raw() {
    let broken_append = r#"<salmon>"Hey." She smiled."#;
    let broken_swipe = r#"<orange:shout>"Wait!"</orange>"#;
    let broken_continue = r#"<salmon>"More." She left."#;
    let raw_quiet = r#"<salmon>"Raw quiet." She left."#;
    let raw_impersonate = r#"<salmon>"Raw user." He left."#;
    let (scene, revision) = Scene::new(
        "reply-auto-repair",
        vec![
            quick(&[broken_append], 0),
            quick(&[broken_swipe], 0),
            quick(&[broken_continue], 0),
            quick(&[raw_quiet], 0),
            quick(&[raw_impersonate], 0),
        ],
    )
    .await;

    let appended = scene
        .reply(json!({"revision": revision, "text": "Hi.", "model": MODEL}))
        .await;
    assert_eq!(
        scene.texts().last().map(String::as_str),
        Some(r#"<salmon>"Hey."</salmon> She smiled."#)
    );

    let revision = done(&appended)["revision"].clone();
    let swiped = scene
        .reply(json!({"revision": revision, "kind": "swipe", "model": MODEL}))
        .await;
    assert_eq!(
        scene.texts().last().map(String::as_str),
        Some(r#"<orange:shout>"Wait!"</orange:shout>"#)
    );

    let revision = done(&swiped)["revision"].clone();
    let continued = scene
        .reply(json!({"revision": revision, "kind": "continue", "model": MODEL}))
        .await;
    assert_eq!(
        scene.texts().last().map(String::as_str),
        Some(r#"<orange:shout>"Wait!"</orange:shout> <salmon>"More."</salmon> She left."#)
    );

    let revision = done(&continued)["revision"].clone();
    let quiet = scene
        .reply(json!({"revision": revision, "kind": "quiet", "text": "Summarize", "model": MODEL}))
        .await;
    assert_eq!(done(&quiet)["text"], raw_quiet);

    let revision = done(&quiet)["revision"].clone();
    let impersonated = scene
        .reply(json!({"revision": revision, "kind": "impersonate", "model": MODEL}))
        .await;
    assert_eq!(done(&impersonated)["text"], raw_impersonate);
}

#[tokio::test]
async fn length_ended_reply_followed_by_continue_keeps_one_container_and_fence() {
    use super::fake::{Answer, data};
    let cut_off = |text: &str| Answer::Stream {
        pieces: vec![
            data(&json!({"choices": [{"delta": {"content": text}}]})),
            data(&json!({"choices": [{"delta": {}, "finish_reason": "length"}]})),
            "data: [DONE]\n\n".to_owned(),
        ],
        pause: std::time::Duration::from_millis(0),
    };
    let (scene, revision) = Scene::new(
        "reply-length-continue",
        vec![
            cut_off("<details>\n<summary>S</summary>\nBody so far"),
            quick(&["more body\n</details>"], 0),
            cut_off("Here:\n```js\nconst x = 1;"),
            quick(&["\nconst y = 2;\n```"], 0),
        ],
    )
    .await;

    let first = scene
        .reply(json!({"revision": revision, "text": "Show details.", "model": MODEL}))
        .await;
    assert_eq!(done(&first)["finish"], "length");
    assert_eq!(
        scene.texts().last().map(String::as_str),
        Some("<details>\n<summary>S</summary>\nBody so far")
    );

    let revision = done(&first)["revision"].clone();
    let continued = scene
        .reply(json!({"revision": revision, "kind": "continue", "model": MODEL}))
        .await;
    assert_eq!(done(&continued)["finish"], "stop");
    assert_eq!(
        scene.texts().last().map(String::as_str),
        Some("<details>\n<summary>S</summary>\nBody so far more body\n</details>")
    );

    let revision = done(&continued)["revision"].clone();
    let fenced = scene
        .reply(json!({"revision": revision, "text": "Show code.", "model": MODEL}))
        .await;
    assert_eq!(done(&fenced)["finish"], "length");
    assert_eq!(
        scene.texts().last().map(String::as_str),
        Some("Here:\n```js\nconst x = 1;")
    );

    let revision = done(&fenced)["revision"].clone();
    let finished_fence = scene
        .reply(json!({"revision": revision, "kind": "continue", "model": MODEL}))
        .await;
    assert_eq!(done(&finished_fence)["finish"], "stop");
    assert_eq!(
        scene.texts().last().map(String::as_str),
        Some("Here:\n```js\nconst x = 1; \nconst y = 2;\n```")
    );
}
