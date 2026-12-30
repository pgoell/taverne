mod areas;
mod conversation;

use axum::Router;
use axum::http::StatusCode;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use taverne::provider::chat::compatible::Dialect;
use taverne::provider::chat::connect::Api;
use taverne::store::characters::Characters;
use tower::ServiceExt;

use crate::chats::reply::fake::{Answer, Fake, data};
use crate::chats::reply::{MODEL, events, posted, quick, streamed};
use crate::chats::{BEA, bea};
use crate::{Fixture, ask};

/// A reply that calls the tools `calls`, each `(id, name, arguments)`.
pub(super) fn calling(calls: &[(&str, &str, Value)]) -> Answer {
    let heads: Vec<Value> = calls
        .iter()
        .enumerate()
        .map(|(index, (id, name, arguments))| {
            json!({"index": index, "id": id, "type": "function",
                "function": {"name": name, "arguments": arguments.to_string()}})
        })
        .collect();
    Answer::Stream {
        pieces: vec![
            data(&json!({"choices": [{"index": 0, "delta": {"tool_calls": heads}}]})),
            data(&json!({
                "choices": [{"index": 0, "delta": {}, "finish_reason": "tool_calls"}],
                "usage": {"prompt_tokens": 100, "completion_tokens": 10},
            })),
            "data: [DONE]\n\n".to_owned(),
        ],
        pause: std::time::Duration::from_millis(2),
    }
}

pub(super) struct Scene {
    pub(super) fixture: Fixture,
    pub(super) fake: Fake,
    app: Router,
}

impl Scene {
    pub(super) async fn new(label: &str, answers: Vec<Answer>) -> Self {
        let fixture = Fixture::new(label);
        bea(&fixture);
        let fake = Fake::start(answers).await;
        let app = fixture.app_asking(&fake.base);
        let (status, _) = ask(
            app.clone(),
            "PUT",
            "/api/keys/openrouter",
            Some(json!({"key": "sk-or-v1-test"})),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        Self { fixture, fake, app }
    }

    pub(super) async fn ask(&self, asked: Value) -> Vec<(String, Value)> {
        let answer = self
            .app
            .clone()
            .oneshot(posted("/api/assistant", &asked))
            .await
            .unwrap();
        assert_eq!(answer.status(), StatusCode::OK);
        let bytes = answer.into_body().collect().await.unwrap().to_bytes();
        events(std::str::from_utf8(&bytes).unwrap())
    }

    pub(super) async fn apply(&self, chosen: Value) -> (StatusCode, Value) {
        ask(
            self.app.clone(),
            "POST",
            "/api/assistant/apply",
            Some(chosen),
        )
        .await
    }

    fn first_mes(&self) -> String {
        Characters::new(self.fixture.data())
            .read(BEA)
            .unwrap()
            .card
            .first_mes
    }
}

pub(super) fn named<'a>(events: &'a [(String, Value)], name: &str) -> Vec<&'a Value> {
    events
        .iter()
        .filter(|(event, _)| event == name)
        .map(|(_, data)| data)
        .collect()
}

pub(super) fn asking(text: &str) -> Value {
    json!({"messages": [{"role": "user", "text": text}], "card": BEA, "model": MODEL})
}

#[tokio::test]
async fn reads_the_card_proposes_a_change_and_writes_nothing() {
    let scene = Scene::new(
        "assistant-proposes",
        vec![
            calling(&[("c1", "read_character", json!({"card": BEA}))]),
            calling(&[(
                "c2",
                "propose_character",
                json!({"card": BEA, "summary": "A sharper greeting.", "fields": {"first_mes": "What now, {{user}}?"}}),
            )]),
            quick(&["I proposed a ", "sharper greeting."], 0),
        ],
    )
    .await;

    let events = scene
        .ask(asking("Make this character's greeting sharper."))
        .await;

    let tools: Vec<&str> = named(&events, "tool")
        .iter()
        .map(|called| called["shown"].as_str().unwrap())
        .collect();
    assert_eq!(tools, ["Read Bea", "Proposed changes to Bea"]);
    let proposals = named(&events, "proposal");
    assert_eq!(proposals.len(), 1);
    assert_ne!(
        proposals[0]["id"], "c2",
        "the server names proposals, not the provider"
    );
    assert_eq!(
        proposals[0]["target"],
        json!({"area": "character", "card": BEA})
    );
    assert_eq!(
        proposals[0]["fields"],
        json!([{"key": "first_mes", "before": "Hello, {{user}}.", "after": "What now, {{user}}?"}])
    );
    assert_eq!(streamed(&events), "I proposed a sharper greeting.");
    assert_eq!(events.last().unwrap().0, "done");
    assert_eq!(
        scene.first_mes(),
        "Hello, {{user}}.",
        "a proposal writes nothing"
    );

    let bodies = scene.fake.bodies();
    let offered: Vec<&str> = bodies[0]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["function"]["name"].as_str().unwrap())
        .collect();
    assert!(offered.contains(&"propose_character"), "{offered:?}");
    assert!(offered.contains(&"read_prompts"), "{offered:?}");
    let system = bodies[0]["messages"][0]["content"].as_str().unwrap();
    assert!(system.contains("card id \"Bea\""), "{system}");
    let result = bodies[1]["messages"].as_array().unwrap().last().unwrap();
    assert_eq!(result["role"], "tool");
    assert!(
        result["content"]
            .as_str()
            .unwrap()
            .contains("Hello, {{user}}."),
        "the model reads the card: {result}"
    );
}

#[tokio::test]
async fn a_field_no_card_has_is_told_to_the_model() {
    let scene = Scene::new(
        "assistant-unknown-field",
        vec![
            calling(&[(
                "c1",
                "propose_character",
                json!({"card": BEA, "summary": "x", "fields": {"mood": "grim"}}),
            )]),
            quick(&["Sorry."], 0),
        ],
    )
    .await;

    let events = scene.ask(asking("Make her grim.")).await;

    let tools = named(&events, "tool");
    assert_eq!(tools[0]["error"], "there is no field \"mood\"");
    assert!(named(&events, "proposal").is_empty());
    let result = scene.fake.bodies()[1]["messages"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    assert_eq!(result["content"], "Error: there is no field \"mood\"");
}

#[tokio::test]
async fn applying_writes_the_chosen_fields_once() {
    let scene = Scene::new("assistant-apply", vec![]).await;
    let chosen = json!({
        "target": {"area": "character", "card": BEA},
        "fields": [{"key": "first_mes", "before": "Hello, {{user}}.", "after": "What now?"}],
    });

    let (status, applied) = scene.apply(chosen.clone()).await;

    assert_eq!(status, StatusCode::OK, "{applied}");
    assert_eq!(applied["target"], BEA);
    assert_eq!(scene.first_mes(), "What now?");
    let (status, refused) = scene.apply(chosen).await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "the field no longer holds the before: {refused}"
    );
}

#[tokio::test]
async fn applying_a_new_character_makes_one() {
    let scene = Scene::new("assistant-apply-new", vec![]).await;

    let (status, applied) = scene
        .apply(json!({
            "target": {"area": "character"},
            "fields": [
                {"key": "name", "before": "", "after": "Mira"},
                {"key": "tags", "before": [], "after": ["fantasy", "mage"]},
            ],
        }))
        .await;

    assert_eq!(status, StatusCode::OK, "{applied}");
    let made = Characters::new(scene.fixture.data())
        .read(applied["target"].as_str().unwrap())
        .unwrap();
    assert_eq!(made.card.name, "Mira");
    assert_eq!(made.card.tags, ["fantasy", "mage"]);
}

#[tokio::test]
async fn proposals_from_repeated_call_ids_are_told_apart() {
    let propose =
        |greeting: &str| json!({"card": BEA, "summary": "x", "fields": {"first_mes": greeting}});
    let scene = Scene::new(
        "assistant-repeated-ids",
        vec![
            calling(&[
                ("call_0", "propose_character", propose("One.")),
                ("call_0", "propose_character", propose("Two.")),
            ]),
            quick(&["I proposed two."], 0),
        ],
    )
    .await;

    let events = scene.ask(asking("Two greetings.")).await;

    let ids: Vec<&Value> = named(&events, "proposal")
        .iter()
        .map(|proposal| &proposal["id"])
        .collect();
    assert_eq!(ids.len(), 2);
    assert_ne!(ids[0], ids[1]);
}

#[tokio::test]
async fn assistant_sanitizes_rp_preset_settings_and_rejects_empty_messages() {
    let scene = Scene::new("assistant-sanitizes", vec![quick(&["Done."], 0)]).await;

    let (status, _) = ask(
        scene.app.clone(),
        "POST",
        "/api/assistant",
        Some(json!({"messages": []})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let events = scene.ask(asking("Check my setup.")).await;
    assert_eq!(events.last().unwrap().0, "done");

    let body = &scene.fake.bodies()[0];
    let temp = body["temperature"].as_f64().unwrap();
    assert!(
        temp <= 0.7,
        "assistant should clamp high RP temperature: {temp}"
    );
    assert!(body.get("repetition_penalty").is_none());
    assert!(body.get("frequency_penalty").is_none());
    assert!(body.get("presence_penalty").is_none());
    assert!(body.get("plugins").is_none());
    assert_eq!(
        body["max_tokens"], 4096,
        "default preset without explicit reasoning effort keeps 4096 max_tokens floor"
    );
}

#[tokio::test]
async fn assistant_raises_max_tokens_floor_only_when_reasoning_is_active() {
    let scene = Scene::new(
        "assistant-reasoning-length",
        vec![quick(&["Off."], 0), quick(&["On."], 0)],
    )
    .await;
    let (status, _) = ask(
        scene.app.clone(),
        "PUT",
        "/api/presets/chat-completion/Default",
        Some(json!({
            "temperature": 1.0,
            "openai_max_tokens": 300,
            "show_thoughts": false,
            "prompts": [],
            "prompt_order": [],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let events = scene.ask(asking("No reasoning.")).await;
    assert_eq!(events.last().unwrap().0, "done");
    assert_eq!(scene.fake.bodies()[0]["max_tokens"], 4096);

    let (status, _) = ask(
        scene.app.clone(),
        "PUT",
        "/api/presets/chat-completion/Default",
        Some(json!({
            "temperature": 1.0,
            "openai_max_tokens": 300,
            "show_thoughts": true,
            "reasoning_effort": "medium",
            "prompts": [],
            "prompt_order": [],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let events = scene.ask(asking("Think and answer.")).await;
    assert_eq!(events.last().unwrap().0, "done");
    assert_eq!(scene.fake.bodies()[1]["max_tokens"], 8192);
}

#[tokio::test]
async fn model_refusal_without_text_emits_error_event() {
    let refused = Answer::Stream {
        pieces: vec![
            data(&json!({
                "choices": [{"index": 0, "delta": {}, "finish_reason": "content_filter"}],
            })),
            "data: [DONE]\n\n".to_owned(),
        ],
        pause: std::time::Duration::from_millis(2),
    };
    let scene = Scene::new("assistant-refused", vec![refused]).await;
    let events = scene.ask(asking("Say something.")).await;
    assert_eq!(events.last().unwrap().0, "error");
}

#[tokio::test]
async fn default_4095_preset_keeps_earlier_turns_and_trims_past_floor() {
    let scene = Scene::new(
        "assistant-trim-history",
        vec![quick(&["Kept."], 0), quick(&["Trimmed."], 0)],
    )
    .await;
    let (status, _) = ask(
        scene.app.clone(),
        "PUT",
        "/api/presets/chat-completion/Default",
        Some(json!({
            "temperature": 1.0,
            "openai_max_context": 4095,
            "openai_max_tokens": 300,
            "prompts": [],
            "prompt_order": [],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let paragraph = "context turn detail ".repeat(500);
    let medium: Vec<Value> = (0..6)
        .map(|i| {
            let role = if i % 2 == 0 { "user" } else { "assistant" };
            json!({"role": role, "text": format!("turn-{i}: {paragraph}")})
        })
        .collect();
    let events = scene
        .ask(json!({"messages": medium, "card": BEA, "model": MODEL}))
        .await;
    assert_eq!(events.last().unwrap().0, "done");
    let sent = scene.fake.bodies()[0]["messages"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(
        sent.len(),
        7,
        "4095-context preset must keep all 6 turns under the 32k floor"
    );
    assert!(sent[1]["content"].as_str().unwrap().starts_with("turn-0:"));

    let huge = "overflow history words ".repeat(2500);
    let long: Vec<Value> = (0..10)
        .map(|i| {
            let role = if i % 2 == 0 { "user" } else { "assistant" };
            json!({"role": role, "text": format!("long-{i}: {huge}")})
        })
        .collect();
    let events = scene
        .ask(json!({"messages": long, "card": BEA, "model": MODEL}))
        .await;
    assert_eq!(events.last().unwrap().0, "done");
    let trimmed = scene.fake.bodies()[1]["messages"]
        .as_array()
        .unwrap()
        .clone();
    assert!(
        trimmed.len() < 11,
        "history over 32k tokens should trim oldest turns: {}",
        trimmed.len()
    );
    assert_eq!(trimmed[0]["role"], "system");
    assert!(
        trimmed.last().unwrap()["content"]
            .as_str()
            .unwrap()
            .starts_with("long-9:")
    );
}

fn claude_reply(text: &str) -> Answer {
    Answer::Stream {
        pieces: vec![
            data(&json!({"type": "message_start", "message": {"usage": {"input_tokens": 10}}})),
            data(&json!({
                "type": "content_block_delta",
                "index": 0,
                "delta": {"type": "text_delta", "text": text},
            })),
            data(&json!({
                "type": "message_delta",
                "delta": {"stop_reason": "end_turn"},
                "usage": {"output_tokens": 5},
            })),
        ],
        pause: std::time::Duration::from_millis(2),
    }
}

#[tokio::test]
async fn deepseek_and_claude_adaptive_raise_max_tokens_for_show_thoughts_auto_effort() {
    let fixture = Fixture::new("assistant-deepseek-auto-thinking");
    bea(&fixture);
    let fake = Fake::start(vec![quick(&["DeepSeek ok."], 0)]).await;
    let app = fixture.app_sending(Api::Compatible(Dialect::DeepSeek), &fake.base);
    let (status, _) = ask(
        app.clone(),
        "PUT",
        "/api/keys/deepseek",
        Some(json!({"key": "sk-ds-test"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = ask(
        app.clone(),
        "PUT",
        "/api/connection",
        Some(json!({"provider": "deepseek", "model": "deepseek-chat"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let answer = app
        .clone()
        .oneshot(posted(
            "/api/assistant",
            &json!({"messages": [{"role": "user", "text": "Check."}], "card": BEA}),
        ))
        .await
        .unwrap();
    assert_eq!(answer.status(), StatusCode::OK);
    let bytes = answer.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(
        events(std::str::from_utf8(&bytes).unwrap())
            .last()
            .unwrap()
            .0,
        "done"
    );
    let body = &fake.bodies()[0];
    assert_eq!(body["thinking"], json!({"type": "enabled"}));
    assert_eq!(body["max_tokens"], 8192);

    let claude_fixture = Fixture::new("assistant-claude-auto-thinking");
    bea(&claude_fixture);
    let claude_fake = Fake::start(vec![claude_reply("Adaptive."), claude_reply("Budgeted.")]).await;
    let claude_app = claude_fixture.app_sending(Api::Claude, &claude_fake.base);
    let (status, _) = ask(
        claude_app.clone(),
        "PUT",
        "/api/keys/claude",
        Some(json!({"key": "sk-ant-test"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = ask(
        claude_app.clone(),
        "PUT",
        "/api/connection",
        Some(json!({"provider": "claude", "model": "claude-opus-4-7"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    for (model, expect_thinking, expect_tokens) in [
        ("claude-opus-4-7", true, 8192),
        ("claude-sonnet-4-5", false, 4096),
    ] {
        let answer = claude_app
            .clone()
            .oneshot(posted(
                "/api/assistant",
                &json!({"messages": [{"role": "user", "text": "Check."}], "card": BEA, "model": model}),
            ))
            .await
            .unwrap();
        assert_eq!(answer.status(), StatusCode::OK);
        let bytes = answer.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(
            events(std::str::from_utf8(&bytes).unwrap())
                .last()
                .unwrap()
                .0,
            "done"
        );
        let bodies = claude_fake.bodies();
        let body = bodies.last().unwrap();
        assert_eq!(body.get("thinking").is_some(), expect_thinking, "{body}");
        assert_eq!(body["max_tokens"], expect_tokens, "{body}");
    }
}
