use serde_json::{Value, json};

use taverne::provider::backend::{
    Backend, Effort, Event, Finish, Medium, Message, Reasoning, Request, Role, Tool, ToolCall,
    Usage,
};
use taverne::provider::chat::connect::{Api, Client};
use taverne::provider::error::ProviderError;
use taverne::provider::key::Key;

use crate::fake::{Answer, Fake, KEY, data, drain};

const MODEL: &str = "gemini-2.5-flash";

fn client(fake: &Fake) -> Client {
    Client::new(Api::Gemini, Key::new(KEY), fake.base())
}

fn stop() -> String {
    data(
        json!({"candidates": [{"content": {"role": "model", "parts": [{"text": "."}]}, "finishReason": "STOP"}]}),
    )
}

async fn sent(request: &Request) -> Value {
    let fake = Fake::start(Answer::Stream(vec![stop()])).await;
    drain(&client(&fake), request).await.expect("a reply");
    serde_json::from_str(&fake.body()).expect("a JSON body")
}

#[tokio::test]
async fn streams_thoughts_text_and_the_implicitly_cached_tokens() {
    let pieces = vec![
        data(
            json!({"candidates": [{"content": {"role": "model", "parts": [{"text": "thinking...", "thought": true}]}}]}),
        ),
        data(json!({"candidates": [{"content": {"role": "model", "parts": [{"text": "Hi"}]}}]})),
        data(json!({
            "candidates": [{"content": {"role": "model", "parts": [{"text": " there"}]}, "finishReason": "STOP"}],
            "usageMetadata": {"promptTokenCount": 1200, "cachedContentTokenCount": 1024, "candidatesTokenCount": 4, "thoughtsTokenCount": 6},
        })),
    ];
    let fake = Fake::start(Answer::Stream(pieces)).await;
    let mut request = Request::new(MODEL, vec![Message::text(Role::User, "hi")]);
    request.reasoning = Some(Reasoning {
        include: true,
        effort: None,
    });

    let events = drain(&client(&fake), &request).await.expect("a reply");

    assert_eq!(
        events,
        vec![
            Event::Reasoning("thinking...".to_owned()),
            Event::Text("Hi".to_owned()),
            Event::Text(" there".to_owned()),
            Event::Finish(Finish::Stop),
            Event::Usage(Usage {
                prompt: 1200,
                cached: 1024,
                completion: 10,
                cost: None,
            }),
        ]
    );
    let head = fake.head();
    assert!(
        head.starts_with(&format!(
            "POST /api/v1/models/{MODEL}:streamGenerateContent?alt=sse "
        )),
        "{head}"
    );
    assert!(head.lines().next().is_some_and(|line| !line.contains(KEY)));
    assert!(
        head.to_lowercase()
            .contains(&format!("x-goog-api-key: {}", KEY.to_lowercase()))
    );
}

#[tokio::test]
async fn the_system_prompt_goes_apart_and_roles_merge_into_turns() {
    let mut request = Request::new(
        MODEL,
        vec![
            Message::text(Role::System, "You are Bea."),
            Message::text(Role::Assistant, "Hello."),
            Message::text(Role::System, "[Scene]"),
            Message {
                name: Some("Ann".to_owned()),
                media: vec![Medium::Image {
                    url: "data:image/jpeg;base64,AAAA".to_owned(),
                    detail: Default::default(),
                }],
                ..Message::text(Role::User, "Look.")
            },
        ],
    );
    request.sampling.temperature = Some(1.1);
    request.sampling.top_k = Some(0);
    request.sampling.max_tokens = Some(1000);
    request.sampling.stop = vec![
        "\nAnn:".to_owned(),
        "a stop string that is far too long".to_owned(),
    ];
    request.reasoning = Some(Reasoning {
        include: false,
        effort: Some(Effort::Low),
    });

    let body = sent(&request).await;

    assert_eq!(
        body["systemInstruction"],
        json!({"parts": [{"text": "You are Bea."}]})
    );
    assert_eq!(
        body["contents"],
        json!([
            {"role": "model", "parts": [{"text": "Hello."}]},
            {"role": "user", "parts": [
                {"text": "[Scene]\n\nAnn: Look."},
                {"inlineData": {"mimeType": "image/jpeg", "data": "AAAA"}},
            ]},
        ])
    );
    assert_eq!(
        body["generationConfig"],
        json!({
            "candidateCount": 1,
            "maxOutputTokens": 1000,
            "temperature": 1.1,
            "stopSequences": ["\nAnn:"],
            "thinkingConfig": {"includeThoughts": false, "thinkingBudget": 100},
        })
    );
    assert_eq!(body["safetySettings"][0]["threshold"], "OFF");
}

#[tokio::test]
async fn function_calls_come_back_as_tool_calls_and_go_back_with_their_names() {
    let pieces = vec![data(json!({
        "candidates": [{"content": {"role": "model", "parts": [{"functionCall": {"name": "roll", "args": {"sides": 20}}}]}, "finishReason": "STOP"}],
    }))];
    let fake = Fake::start(Answer::Stream(pieces)).await;
    let mut request = Request::new(
        "gemini-3-pro-preview",
        vec![
            Message::text(Role::User, "roll"),
            Message {
                tool_calls: vec![ToolCall {
                    id: "call_0".to_owned(),
                    name: "roll".to_owned(),
                    arguments: "{\"sides\":6}".to_owned(),
                }],
                ..Message::text(Role::Assistant, "")
            },
            Message {
                tool_call_id: Some("call_0".to_owned()),
                ..Message::text(Role::Tool, "4")
            },
        ],
    );
    request.tools = vec![Tool {
        name: "roll".to_owned(),
        description: "Rolls dice.".to_owned(),
        parameters: json!({"$schema": "x", "type": "object", "properties": {"sides": {"type": "integer"}}}),
    }];

    let events = drain(&client(&fake), &request).await.expect("a reply");

    assert!(events.contains(&Event::ToolCalls(vec![ToolCall {
        id: "call_0".to_owned(),
        name: "roll".to_owned(),
        arguments: "{\"sides\":20}".to_owned(),
    }])));
    let body: Value = serde_json::from_str(&fake.body()).expect("JSON");
    assert_eq!(
        body["contents"][1]["parts"][0],
        json!({"functionCall": {"name": "roll", "args": {"sides": 6}}, "thoughtSignature": "skip_thought_signature_validator"})
    );
    assert_eq!(
        body["contents"][2]["parts"][0]["functionResponse"]["name"],
        "roll"
    );
    assert_eq!(
        body["tools"][0]["functionDeclarations"][0]["parametersJsonSchema"],
        json!({"type": "object", "properties": {"sides": {"type": "integer"}}})
    );
    assert_eq!(body["toolConfig"]["functionCallingConfig"]["mode"], "AUTO");
}

#[tokio::test]
async fn duplicate_call_ids_in_one_round_keep_their_distinct_function_names() {
    let pieces = vec![data(json!({
        "candidates": [{"content": {"role": "model", "parts": [{"text": "ok"}]}, "finishReason": "STOP"}],
    }))];
    let fake = Fake::start(Answer::Stream(pieces)).await;
    let request = Request::new(
        MODEL,
        vec![
            Message::text(Role::User, "do both"),
            Message {
                tool_calls: vec![
                    ToolCall {
                        id: "dup".to_owned(),
                        name: "first_tool".to_owned(),
                        arguments: "{}".to_owned(),
                    },
                    ToolCall {
                        id: "dup".to_owned(),
                        name: "second_tool".to_owned(),
                        arguments: "{}".to_owned(),
                    },
                ],
                ..Message::text(Role::Assistant, "")
            },
            Message {
                tool_call_id: Some("dup".to_owned()),
                ..Message::text(Role::Tool, "one")
            },
            Message {
                tool_call_id: Some("dup".to_owned()),
                ..Message::text(Role::Tool, "two")
            },
        ],
    );

    let _ = drain(&client(&fake), &request).await.expect("a reply");
    let body: Value = serde_json::from_str(&fake.body()).expect("JSON");
    assert_eq!(
        body["contents"][2]["parts"][0]["functionResponse"]["name"],
        "first_tool"
    );
    assert_eq!(
        body["contents"][2]["parts"][1]["functionResponse"]["name"],
        "second_tool"
    );
}

#[tokio::test]
async fn a_blocked_prompt_is_refused() {
    let fake = Fake::start(Answer::Stream(vec![data(
        json!({"promptFeedback": {"blockReason": "PROHIBITED_CONTENT"}}),
    )]))
    .await;
    let request = Request::new(MODEL, vec![Message::text(Role::User, "hi")]);

    let failed = drain(&client(&fake), &request).await;

    assert!(
        matches!(&failed, Err(ProviderError::Refused { reasons }) if reasons == &["PROHIBITED_CONTENT"]),
        "{failed:?}"
    );
}

#[tokio::test]
async fn lists_the_models_that_generate_content() {
    let fake = Fake::start(Answer::Body(
        200,
        json!({"models": [
            {"name": "models/gemini-2.5-pro", "displayName": "Gemini 2.5 Pro", "inputTokenLimit": 1_048_576, "outputTokenLimit": 65_536, "supportedGenerationMethods": ["generateContent", "countTokens"]},
            {"name": "models/text-embedding-004", "displayName": "Embedding", "supportedGenerationMethods": ["embedContent"]},
        ]})
        .to_string(),
    ))
    .await;

    let models = client(&fake).models().await.expect("a list");

    assert_eq!(models.len(), 1);
    assert_eq!(models[0].id, "gemini-2.5-pro");
    assert_eq!(models[0].name, "Gemini 2.5 Pro");
    assert_eq!(models[0].context_length, 1_114_112);
    assert!(models[0].inputs.image && models[0].inputs.audio);
}
