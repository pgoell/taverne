use axum::Router;
use axum::http::StatusCode;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use taverne::provider::chat::compatible::Dialect;
use taverne::provider::chat::connect::Api;
use tower::ServiceExt;

use super::{Scene, asking};
use crate::chats::reply::fake::{Answer, Fake, data};
use crate::chats::reply::{MODEL, events, posted, quick};
use crate::chats::{BEA, bea};
use crate::{Fixture, ask};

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

async fn direct_app(
    label: &str,
    api: Api,
    provider: &str,
    model: &str,
    answers: Vec<Answer>,
) -> (Fixture, Fake, Router) {
    let fixture = Fixture::new(label);
    bea(&fixture);
    let fake = Fake::start(answers).await;
    let app = fixture.app_sending(api, &fake.base);
    let (status, _) = ask(
        app.clone(),
        "PUT",
        &format!("/api/keys/{provider}"),
        Some(json!({"key": format!("sk-{provider}-test")})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = ask(
        app.clone(),
        "PUT",
        "/api/connection",
        Some(json!({"provider": provider, "model": model})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    (fixture, fake, app)
}

async fn ask_done(app: &Router, asked: Value) {
    let answer = app
        .clone()
        .oneshot(posted("/api/assistant", &asked))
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

#[tokio::test]
async fn deepseek_and_claude_adaptive_raise_max_tokens_for_show_thoughts_auto_effort() {
    let (_ds_fix, ds_fake, ds_app) = direct_app(
        "assistant-deepseek-auto-thinking",
        Api::Compatible(Dialect::DeepSeek),
        "deepseek",
        "deepseek-chat",
        vec![quick(&["DeepSeek ok."], 0)],
    )
    .await;
    ask_done(
        &ds_app,
        json!({"messages": [{"role": "user", "text": "Check."}], "card": BEA}),
    )
    .await;
    let body = &ds_fake.bodies()[0];
    assert_eq!(body["thinking"], json!({"type": "enabled"}));
    assert_eq!(body["max_tokens"], 8192);

    let (_cl_fix, cl_fake, cl_app) = direct_app(
        "assistant-claude-auto-thinking",
        Api::Claude,
        "claude",
        "claude-opus-4-7",
        vec![claude_reply("Adaptive."), claude_reply("Budgeted.")],
    )
    .await;
    for (model, expect_thinking, expect_tokens) in [
        ("claude-opus-4-7", true, 8192),
        ("claude-sonnet-4-5", false, 4096),
    ] {
        ask_done(
            &cl_app,
            json!({"messages": [{"role": "user", "text": "Check."}], "card": BEA, "model": model}),
        )
        .await;
        let bodies = cl_fake.bodies();
        let body = bodies.last().unwrap();
        assert_eq!(body.get("thinking").is_some(), expect_thinking, "{body}");
        assert_eq!(body["max_tokens"], expect_tokens, "{body}");
    }
}

#[tokio::test]
async fn always_reasoning_models_raise_max_tokens_with_auto_effort() {
    let (_subq_fix, subq_fake, subq_app) = direct_app(
        "assistant-subq-auto-thinking",
        Api::Compatible(Dialect::SubQ),
        "subq",
        "subq-model",
        vec![quick(&["SubQ ok."], 0)],
    )
    .await;
    ask_done(
        &subq_app,
        json!({"messages": [{"role": "user", "text": "Check."}], "card": BEA}),
    )
    .await;
    assert_eq!(subq_fake.bodies()[0]["max_tokens"], 8192);

    let (_oai_fix, oai_fake, oai_app) = direct_app(
        "assistant-openai-o3-auto-thinking",
        Api::Compatible(Dialect::OpenAi),
        "openai",
        "o3",
        vec![quick(&["o3 ok."], 0)],
    )
    .await;
    ask_done(
        &oai_app,
        json!({"messages": [{"role": "user", "text": "Check."}], "card": BEA}),
    )
    .await;
    assert_eq!(oai_fake.bodies()[0]["max_completion_tokens"], 8192);

    let or_scene = Scene::new(
        "assistant-openrouter-always-reasoning",
        vec![quick(&["OR o3 ok."], 0), quick(&["OR gemini ok."], 0)],
    )
    .await;
    for model in ["openai/o3", "google/gemini-2.5-pro"] {
        let events = or_scene
            .ask(json!({"messages": [{"role": "user", "text": "Check."}], "card": BEA, "model": model}))
            .await;
        assert_eq!(events.last().unwrap().0, "done");
    }
    assert_eq!(or_scene.fake.bodies()[0]["max_tokens"], 8192);
    assert_eq!(or_scene.fake.bodies()[1]["max_tokens"], 8192);

    let (_groq_fix, groq_fake, groq_app) = direct_app(
        "assistant-groq-gpt-oss-auto-thinking",
        Api::Compatible(Dialect::Groq),
        "groq",
        "openai/gpt-oss-120b",
        vec![quick(&["Groq ok."], 0)],
    )
    .await;
    ask_done(
        &groq_app,
        json!({"messages": [{"role": "user", "text": "Check."}], "card": BEA}),
    )
    .await;
    assert_eq!(groq_fake.bodies()[0]["max_tokens"], 8192);
}

#[tokio::test]
async fn cached_openrouter_reasoning_parameter_raises_max_tokens_unless_effort_none() {
    let catalog = json!({"data": [{
        "id": "acme/new-model",
        "name": "Acme New Model",
        "context_length": 64_000,
        "pricing": {},
        "supported_parameters": ["reasoning"],
    }]});
    let scene = Scene::new(
        "assistant-cached-model-reasoning",
        vec![
            Answer::Body(200, catalog.to_string()),
            quick(&["Auto."], 0),
            quick(&["None."], 0),
        ],
    )
    .await;
    let (status, _) = ask(scene.app.clone(), "GET", "/api/models", None).await;
    assert_eq!(status, StatusCode::OK);

    let asked = json!({
        "messages": [{"role": "user", "text": "Check."}],
        "card": BEA,
        "model": "acme/new-model",
    });
    let events = scene.ask(asked.clone()).await;
    assert_eq!(events.last().unwrap().0, "done");
    assert_eq!(scene.fake.bodies()[1]["max_tokens"], 8192);

    let (status, _) = ask(
        scene.app.clone(),
        "PUT",
        "/api/presets/chat-completion/Default",
        Some(json!({
            "temperature": 1.0,
            "openai_max_tokens": 300,
            "show_thoughts": false,
            "reasoning_effort": "min",
            "prompts": [],
            "prompt_order": [],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let events = scene.ask(asked).await;
    assert_eq!(events.last().unwrap().0, "done");
    assert_eq!(scene.fake.bodies()[2]["reasoning"]["effort"], "none");
    assert_eq!(scene.fake.bodies()[2]["max_tokens"], 4096);
}
