use futures_util::StreamExt;
use serde_json::{Value, json};

use taverne::provider::backend::{
    Backend, Effort, Event, Finish, Reasoning, Request, Routing, Sampling, ToolCall,
};
use taverne::provider::chat::openrouter::client::{BASE, Client, KEY_VAR};
use taverne::provider::error::ProviderError;
use taverne::provider::key::Key;

use crate::fake::{Answer, Fake, KEY, ask, data, drain};

const DONE: &str = "data: [DONE]\n\n";

#[tokio::test]
async fn streams_a_reply() {
    let pieces = vec![
        ": OPENROUTER PROCESSING\n\n".to_owned(),
        "data: {\"choices\":[{\"delta\":{\"content\":\"Hel".to_owned(),
        "lo\"}}]}\n\n".to_owned(),
        data(json!({"choices": [{"delta": {"content": " there"}, "finish_reason": "stop"}]})),
        DONE.to_owned(),
    ];
    let fake = Fake::start(Answer::Stream(pieces)).await;

    let events = drain(&fake.client(), &ask("hi")).await.expect("a reply");

    assert_eq!(
        events,
        vec![
            Event::Text("Hello".to_owned()),
            Event::Text(" there".to_owned()),
            Event::Finish(Finish::Stop),
        ]
    );
}

#[tokio::test]
async fn streams_reasoning_apart_from_the_text() {
    let pieces = vec![
        data(json!({"choices": [{"delta": {"reasoning": "weighing it up"}}]})),
        data(json!({"choices": [{"delta": {"content": "yes"}, "finish_reason": "stop"}]})),
        DONE.to_owned(),
    ];
    let fake = Fake::start(Answer::Stream(pieces)).await;

    let mut request = ask("decide");
    request.reasoning = Some(Reasoning {
        include: true,
        effort: Some(Effort::High),
    });
    let events = drain(&fake.client(), &request).await.expect("a reply");

    assert_eq!(
        events,
        vec![
            Event::Reasoning("weighing it up".to_owned()),
            Event::Text("yes".to_owned()),
            Event::Finish(Finish::Stop),
        ]
    );
    let body: Value = serde_json::from_str(&fake.body()).expect("a JSON body");
    assert_eq!(body["reasoning"]["effort"], "high");
    assert_eq!(body["include_reasoning"], true);
}

#[tokio::test]
async fn reports_a_failure_that_arrives_mid_reply() {
    let pieces = vec![
        data(json!({"choices": [{"delta": {"content": "half"}}]})),
        data(json!({
            "error": {"code": 429, "message": "rate limit exceeded"},
            "choices": [{"delta": {}, "finish_reason": "error"}],
        })),
        DONE.to_owned(),
    ];
    let fake = Fake::start(Answer::Stream(pieces)).await;
    let client = fake.client();

    let mut events = client.reply(&ask("hi")).await.expect("a reply");

    let first = events.next().await.expect("an event").expect("text");
    assert_eq!(first, Event::Text("half".to_owned()));
    let error = events
        .next()
        .await
        .expect("an event")
        .expect_err("a failure");
    assert!(matches!(error, ProviderError::RateLimit), "{error:?}");
    assert!(
        events.next().await.is_none(),
        "the reply goes on past a failure"
    );
}

#[tokio::test]
async fn sends_the_model_the_settings_and_the_routing() {
    let fake = Fake::start(Answer::Stream(vec![DONE.to_owned()])).await;

    let mut request = Request::new("anthropic/claude-3.5-haiku", ask("hi").messages);
    request.sampling = Sampling {
        temperature: Some(0.8),
        top_p: Some(0.9),
        top_k: Some(40),
        min_p: Some(0.05),
        top_a: Some(0.1),
        repetition_penalty: Some(1.1),
        frequency_penalty: Some(0.2),
        presence_penalty: Some(0.3),
        max_tokens: Some(256),
        seed: Some(7),
        stop: vec!["\nUser:".to_owned()],
    };
    request.routing = Routing {
        order: vec!["anthropic".to_owned()],
        allow_fallbacks: false,
    };
    drain(&fake.client(), &request).await.expect("a reply");

    let body: Value = serde_json::from_str(&fake.body()).expect("a JSON body");
    assert_eq!(body["model"], "anthropic/claude-3.5-haiku");
    assert_eq!(body["stream"], true);
    assert_eq!(body["messages"], json!([{"role": "user", "content": "hi"}]));
    assert_eq!(body["temperature"], 0.8);
    assert_eq!(body["top_p"], 0.9);
    assert_eq!(body["top_k"], 40);
    assert_eq!(body["min_p"], 0.05);
    assert_eq!(body["top_a"], 0.1);
    assert_eq!(body["repetition_penalty"], 1.1);
    assert_eq!(body["frequency_penalty"], 0.2);
    assert_eq!(body["presence_penalty"], 0.3);
    assert_eq!(body["max_tokens"], 256);
    assert_eq!(body["seed"], 7);
    assert_eq!(body["stop"], json!(["\nUser:"]));
    assert_eq!(
        body["provider"],
        json!({"order": ["anthropic"], "allow_fallbacks": false})
    );

    let head = fake.head();
    assert!(head.contains(&format!("Bearer {KEY}")), "{head}");
    let lower = head.to_lowercase();
    assert!(lower.contains("x-title: taverne"), "{head}");
    assert!(
        lower.contains("http-referer: https://github.com/pgoell/taverne"),
        "{head}"
    );
}

#[tokio::test]
async fn leaves_out_what_the_request_did_not_ask_for() {
    let fake = Fake::start(Answer::Stream(vec![DONE.to_owned()])).await;

    drain(&fake.client(), &ask("hi")).await.expect("a reply");

    let body: Value = serde_json::from_str(&fake.body()).expect("a JSON body");
    assert_eq!(body.get("provider"), None);
    assert_eq!(body.get("reasoning"), None);
    assert_eq!(body.get("include_reasoning"), None);
    assert_eq!(body.get("temperature"), None);
    assert_eq!(body.get("stop"), None);
}

#[tokio::test]
async fn stops_the_request_when_the_caller_drops_the_reply() {
    let mut pieces = vec![data(json!({"choices": [{"delta": {"content": "first"}}]}))];
    pieces.extend(std::iter::repeat_n(
        data(json!({"choices": [{"delta": {"content": "more"}}]})),
        60,
    ));
    let fake = Fake::start(Answer::Stream(pieces)).await;
    let client = fake.client();

    let mut events = client.reply(&ask("hi")).await.expect("a reply");
    let first = events.next().await.expect("an event").expect("text");
    assert_eq!(first, Event::Text("first".to_owned()));
    drop(events);

    assert!(fake.client_left().await, "the server kept writing");
    assert!(fake.written() < 61, "the whole reply went out anyway");
}

/// The one run against the real API. It needs a key in the environment and
/// spends a few tokens on the cheapest model:
///
/// ```sh
/// OPENROUTER_API_KEY=sk-or-... cargo nextest run --run-ignored all -E 'test(reaches_the_real_api)' --no-capture
/// ```
#[tokio::test]
#[ignore = "needs OPENROUTER_API_KEY and spends a few tokens"]
async fn reaches_the_real_api() {
    let client = Client::new(Key::from_env(KEY_VAR).expect("a key"), BASE);

    let models = client.models().await.expect("the model list");
    let cheap = models
        .iter()
        .find(|model| model.id == "openai/gpt-4o-mini")
        .expect("gpt-4o-mini");
    println!("{} models, among them {cheap:?}", models.len());

    let mut request = ask("Say \"taverne works\" and nothing else.");
    request.sampling.max_tokens = Some(16);
    request.sampling.temperature = Some(0.0);
    let events = drain(&client, &request).await.expect("a reply");

    println!("{events:#?}");
    let text: String = events
        .iter()
        .filter_map(|event| match event {
            Event::Text(text) => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert!(!text.is_empty(), "the reply held no text");
}

#[tokio::test]
async fn puts_tool_calls_together_from_their_deltas_and_hands_them_over_at_the_end() {
    let delta =
        |calls: Value| data(json!({"choices": [{"index": 0, "delta": {"tool_calls": calls}}]}));
    let pieces = vec![
        delta(json!([{"index": 0, "id": "call_a", "type": "function",
            "function": {"name": "roll_dice", "arguments": ""}}])),
        delta(json!([{"index": 1, "id": "call_b", "type": "function",
            "function": {"name": "weather", "arguments": "{\"ci"}}])),
        delta(json!([{"index": 0, "function": {"arguments": "{\"formula\":"}}])),
        delta(json!([{"index": 0, "function": {"arguments": "\"2d6\"}"}},
            {"index": 1, "function": {"arguments": "ty\":\"Bonn\"}"}}])),
        data(json!({"choices": [{"index": 0, "delta": {}, "finish_reason": "tool_calls"}]})),
        DONE.to_owned(),
    ];
    let fake = Fake::start(Answer::Stream(pieces)).await;

    let events = drain(&fake.client(), &ask("hi")).await.expect("a reply");

    assert_eq!(
        events,
        vec![
            Event::Finish(Finish::Other("tool_calls".to_owned())),
            Event::ToolCalls(vec![
                ToolCall {
                    id: "call_a".to_owned(),
                    name: "roll_dice".to_owned(),
                    arguments: "{\"formula\":\"2d6\"}".to_owned(),
                },
                ToolCall {
                    id: "call_b".to_owned(),
                    name: "weather".to_owned(),
                    arguments: "{\"city\":\"Bonn\"}".to_owned(),
                },
            ]),
        ]
    );
}
