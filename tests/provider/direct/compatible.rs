use std::collections::BTreeMap;

use serde_json::{Value, json};

use taverne::provider::backend::{
    Backend, Effort, Event, Finish, Message, Reasoning, Request, Role, Usage,
};
use taverne::provider::chat::compatible::Dialect;
use taverne::provider::chat::connect::{Api, Client};
use taverne::provider::key::Key;

use crate::fake::{Answer, Fake, KEY, data, drain};

const DONE: &str = "data: [DONE]\n\n";

fn client(fake: &Fake, dialect: Dialect, key: &str) -> Client {
    Client::new(Api::Compatible(dialect), Key::new(key), fake.base())
}

fn stop() -> Vec<String> {
    vec![
        data(json!({"choices": [{"delta": {"content": "ok"}, "finish_reason": "stop"}]})),
        DONE.to_owned(),
    ]
}

async fn sent(dialect: Dialect, request: &Request) -> (Value, String) {
    let fake = Fake::start(Answer::Stream(stop())).await;
    drain(&client(&fake, dialect, KEY), request)
        .await
        .expect("a reply");
    (
        serde_json::from_str(&fake.body()).expect("a JSON body"),
        fake.head(),
    )
}

fn sampled(model: &str) -> Request {
    let mut request = Request::new(model, vec![Message::text(Role::User, "hi")]);
    request.sampling.temperature = Some(0.8);
    request.sampling.top_p = Some(0.95);
    request.sampling.top_k = Some(40);
    request.sampling.min_p = Some(0.1);
    request.sampling.frequency_penalty = Some(0.2);
    request.sampling.max_tokens = Some(500);
    request.sampling.seed = Some(7);
    request.sampling.stop = vec!["\nAnn:".to_owned()];
    request.logit_bias = BTreeMap::from([(15, -100.0)]);
    request
}

#[tokio::test]
async fn openai_gets_its_own_samplers_and_asks_for_the_usage() {
    let (body, head) = sent(Dialect::OpenAi, &sampled("gpt-4o")).await;

    assert!(head.starts_with("POST /api/v1/chat/completions "), "{head}");
    assert!(head.contains(&format!("Bearer {KEY}")) || head.contains(&format!("bearer {KEY}")));
    assert_eq!(body["stream_options"], json!({"include_usage": true}));
    assert_eq!(body["temperature"], 0.8);
    assert_eq!(body["max_tokens"], 500);
    assert_eq!(body["seed"], 7);
    assert_eq!(body["logit_bias"], json!({"15": -100.0}));
    assert!(
        body.get("top_k").is_none() && body.get("min_p").is_none(),
        "{body}"
    );
}

#[tokio::test]
async fn an_openai_reasoning_model_takes_completion_tokens_and_an_effort() {
    let mut request = sampled("gpt-5-mini");
    request.reasoning = Some(Reasoning {
        include: false,
        effort: Some(Effort::Low),
    });

    let (body, _) = sent(Dialect::OpenAi, &request).await;

    assert_eq!(body["max_completion_tokens"], 500);
    assert_eq!(body["reasoning_effort"], "low");
    for dropped in [
        "max_tokens",
        "temperature",
        "top_p",
        "frequency_penalty",
        "stop",
        "logit_bias",
    ] {
        assert!(body.get(dropped).is_none(), "{dropped} in {body}");
    }
}

#[tokio::test]
async fn mistral_continues_a_reply_and_takes_no_stream_options() {
    let mut request = sampled("mistral-large-latest");
    request
        .messages
        .push(Message::text(Role::Assistant, "Well"));

    let (body, _) = sent(Dialect::Mistral, &request).await;

    assert_eq!(body["random_seed"], 7);
    assert_eq!(body["safe_prompt"], false);
    assert_eq!(body["messages"][1]["prefix"], true);
    assert!(body.get("seed").is_none() && body.get("stream_options").is_none());
    assert!(body.get("logit_bias").is_none());
}

#[tokio::test]
async fn deepseek_streams_reasoning_and_counts_its_cache_hits() {
    let pieces = vec![
        data(json!({"choices": [{"delta": {"reasoning_content": "think"}}]})),
        data(json!({"choices": [{"delta": {"content": "ok"}, "finish_reason": "stop"}]})),
        data(
            json!({"choices": [], "usage": {"prompt_tokens": 900, "prompt_cache_hit_tokens": 640, "completion_tokens": 12}}),
        ),
        DONE.to_owned(),
    ];
    let fake = Fake::start(Answer::Stream(pieces)).await;
    let mut request = Request::new("deepseek-reasoner", vec![Message::text(Role::User, "hi")]);
    request.reasoning = Some(Reasoning {
        include: true,
        effort: None,
    });

    let events = drain(&client(&fake, Dialect::DeepSeek, KEY), &request)
        .await
        .expect("a reply");

    assert_eq!(
        events,
        vec![
            Event::Reasoning("think".to_owned()),
            Event::Text("ok".to_owned()),
            Event::Finish(Finish::Stop),
            Event::Usage(Usage {
                prompt: 900,
                cached: 640,
                completion: 12,
                cost: None,
            }),
        ]
    );
    let body: Value = serde_json::from_str(&fake.body()).expect("JSON");
    assert_eq!(body["thinking"], json!({"type": "enabled"}));
}

#[tokio::test]
async fn a_grok_4_model_takes_no_penalties_or_stop_strings() {
    let (body, _) = sent(Dialect::XAi, &sampled("grok-4")).await;

    assert!(body.get("frequency_penalty").is_none() && body.get("stop").is_none());
    assert_eq!(body["temperature"], 0.8);
}

#[tokio::test]
async fn subq_gets_no_temperature_four_stops_and_never_an_effort_of_none() {
    let mut request = sampled("subq-savant-1.4");
    request.sampling.stop = (1..=5).map(|n| format!("stop {n}")).collect();
    request.reasoning = Some(Reasoning {
        include: false,
        effort: Some(Effort::None),
    });

    let (body, head) = sent(Dialect::SubQ, &request).await;

    assert!(head.starts_with("POST /api/v1/chat/completions "), "{head}");
    assert!(body.get("temperature").is_none() && body.get("reasoning_effort").is_none());
    assert_eq!(body["stop"].as_array().map(Vec::len), Some(4));
    assert_eq!(body["max_tokens"], 500);
    assert_eq!(body["stream_options"], json!({"include_usage": true}));

    request.reasoning = Some(Reasoning {
        include: false,
        effort: Some(Effort::High),
    });
    let (body, _) = sent(Dialect::SubQ, &request).await;
    assert_eq!(body["reasoning_effort"], "high");
}

#[tokio::test]
async fn subq_s_encrypted_reasoning_is_not_shown() {
    let fake = Fake::start(Answer::Stream(vec![
        data(json!({"choices": [{"delta": {"reasoning": "rt1.0.c2VjcmV0"}}]})),
        data(json!({"choices": [{"delta": {"content": "ok"}, "finish_reason": "stop"}]})),
        DONE.to_owned(),
    ]))
    .await;
    let request = Request::new("subq-savant-1.4", vec![Message::text(Role::User, "hi")]);

    let events = drain(&client(&fake, Dialect::SubQ, KEY), &request)
        .await
        .expect("a reply");

    assert_eq!(
        events,
        vec![Event::Text("ok".to_owned()), Event::Finish(Finish::Stop)]
    );
}

#[tokio::test]
async fn a_custom_server_without_a_key_is_sent_none() {
    let fake = Fake::start(Answer::Stream(stop())).await;

    drain(&client(&fake, Dialect::Custom, ""), &sampled("local"))
        .await
        .expect("a reply");

    assert!(!fake.head().to_lowercase().contains("authorization"));
}

#[tokio::test]
async fn lists_the_models_with_what_the_api_says_of_them() {
    let fake = Fake::start(Answer::Body(
        200,
        json!({"object": "list", "data": [
            {"id": "pixtral-large-latest", "max_context_length": 131_072, "capabilities": {"vision": true}},
            {"id": "llama-3.3-70b", "context_window": 8192},
        ]})
        .to_string(),
    ))
    .await;

    let models = client(&fake, Dialect::Mistral, KEY)
        .models()
        .await
        .expect("a list");

    assert_eq!(models.len(), 2);
    assert_eq!(models[0].context_length, 131_072);
    assert!(models[0].inputs.image);
    assert_eq!(models[1].context_length, 8192);
    assert!(!models[1].inputs.image);
    assert!(fake.head().starts_with("GET /api/v1/models "));
}
