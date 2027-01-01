use serde_json::{Value, json};

use taverne::provider::backend::{
    Caching, Effort, Event, Finish, Lifetime, Message, Reasoning, Request, Role, Tool, ToolCall,
    Usage,
};
use taverne::provider::chat::connect::{Api, Client};
use taverne::provider::error::ProviderError;
use taverne::provider::key::Key;

use crate::fake::{Answer, Fake, KEY, data, drain};

const MODEL: &str = "claude-sonnet-4-5";

fn client(fake: &Fake) -> Client {
    Client::new(Api::Claude, Key::new(KEY), fake.base())
}

fn said(role: Role, name: Option<&str>, text: &str) -> Message {
    Message {
        name: name.map(str::to_owned),
        ..Message::text(role, text)
    }
}

fn ended() -> Vec<String> {
    vec![
        data(
            json!({"type": "message_delta", "delta": {"stop_reason": "end_turn"}, "usage": {"output_tokens": 3}}),
        ),
        data(json!({"type": "message_stop"})),
    ]
}

async fn sent(request: &Request) -> (Value, String) {
    let fake = Fake::start(Answer::Stream(ended())).await;
    drain(&client(&fake), request).await.expect("a reply");
    (
        serde_json::from_str(&fake.body()).expect("a JSON body"),
        fake.head(),
    )
}

#[tokio::test]
async fn streams_text_thinking_and_the_cached_part_of_the_prompt() {
    let mut pieces = vec![
        "event: message_start\n".to_owned(),
        data(json!({"type": "message_start", "message": {"usage": {
            "input_tokens": 10, "cache_read_input_tokens": 80, "cache_creation_input_tokens": 5, "output_tokens": 1,
        }}})),
        data(json!({"type": "content_block_start", "index": 0, "content_block": {"type": "thinking", "thinking": ""}})),
        data(json!({"type": "content_block_delta", "index": 0, "delta": {"type": "thinking_delta", "thinking": "hmm"}})),
        data(json!({"type": "content_block_delta", "index": 0, "delta": {"type": "signature_delta", "signature": "sig"}})),
        data(json!({"type": "content_block_start", "index": 1, "content_block": {"type": "text", "text": ""}})),
        "data: {\"type\": \"content_block_delta\", \"index\": 1, \"delta\": {\"type\": \"text_delta\", \"text\": \"Hel".to_owned(),
        "lo\"}}\n\n".to_owned(),
        "event: ping\ndata: {\"type\": \"ping\"}\n\n".to_owned(),
    ];
    pieces.extend(ended());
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
            Event::Reasoning("hmm".to_owned()),
            Event::Text("Hello".to_owned()),
            Event::Finish(Finish::Stop),
            Event::Usage(Usage {
                prompt: 95,
                cached: 80,
                completion: 3,
                cost: None,
            }),
        ]
    );
    let head = fake.head().to_lowercase();
    assert!(head.starts_with("post /api/v1/messages "), "{head}");
    assert!(head.contains(&format!("x-api-key: {}", KEY.to_lowercase())));
    assert!(head.contains("anthropic-version: 2023-06-01"));
    assert!(!head.contains("authorization"), "{head}");
}

#[tokio::test]
async fn the_system_prompt_goes_apart_and_one_role_makes_one_turn() {
    let request = Request::new(
        MODEL,
        vec![
            Message::text(Role::System, "You are Bea."),
            Message::text(Role::System, "Be brief."),
            said(Role::Assistant, Some("Bea"), "Hello."),
            Message::text(Role::System, "[Scene: a bar]"),
            said(Role::User, Some("Ann"), "Hi."),
            said(Role::User, Some("example_user"), ""),
        ],
    );

    let (body, _) = sent(&request).await;

    assert_eq!(
        body["system"],
        json!([
            {"type": "text", "text": "You are Bea."},
            {"type": "text", "text": "Be brief."},
        ])
    );
    assert_eq!(
        body["messages"],
        json!([
            {"role": "assistant", "content": [{"type": "text", "text": "Bea: Hello."}]},
            {"role": "user", "content": [
                {"type": "text", "text": "[Scene: a bar]"},
                {"type": "text", "text": "Ann: Hi."},
                {"type": "text", "text": "\u{200b}"},
            ]},
        ])
    );
    assert_eq!(body["max_tokens"], 4096);
    assert_eq!(body["stream"], true);
}

#[tokio::test]
async fn caching_marks_the_system_prompt_the_tools_and_two_depths() {
    let mut messages = vec![Message::text(Role::System, "card")];
    for turn in 0..4 {
        messages.push(Message::text(Role::User, format!("u{turn}")));
        messages.push(Message::text(Role::Assistant, format!("a{turn}")));
    }
    messages.push(Message::text(Role::User, "now"));
    let mut request = Request::new(MODEL, messages);
    request.caching = Caching {
        at_depth: Some(2),
        system_prompt: true,
        lifetime: Lifetime::OneHour,
    };
    request.tools = vec![Tool {
        name: "roll".to_owned(),
        description: "Rolls dice.".to_owned(),
        parameters: json!({"type": "object", "properties": {}}),
    }];

    let (body, _) = sent(&request).await;

    let mark = json!({"type": "ephemeral", "ttl": "1h"});
    assert_eq!(body["system"][0]["cache_control"], mark);
    assert_eq!(body["tools"][0]["cache_control"], mark);
    let marked: Vec<usize> = body["messages"]
        .as_array()
        .expect("messages")
        .iter()
        .enumerate()
        .filter(|(_, message)| message["content"][0].get("cache_control").is_some())
        .map(|(index, _)| index)
        .collect();
    assert_eq!(marked, [4, 6]);
    assert_eq!(body["tool_choice"], json!({"type": "auto"}));
}

#[tokio::test]
async fn skips_blank_leading_system_messages_when_marking_system_prompt() {
    let mut request = Request::new(
        MODEL,
        vec![
            Message::text(Role::System, "You are Bea."),
            Message::text(Role::System, "   "),
            Message::text(Role::User, "Hi."),
        ],
    );
    request.caching = Caching {
        at_depth: None,
        system_prompt: true,
        lifetime: Lifetime::FiveMinutes,
    };

    let (body, _) = sent(&request).await;

    assert_eq!(
        body["system"],
        json!([
            {
                "type": "text",
                "text": "You are Bea.",
                "cache_control": {"type": "ephemeral", "ttl": "5m"}
            }
        ])
    );
}

#[tokio::test]
async fn a_thinking_budget_drops_the_samplers_and_a_prefill_turns_user() {
    let mut request = Request::new(
        "claude-sonnet-4-20250514",
        vec![
            Message::text(Role::User, "hi"),
            Message::text(Role::Assistant, "Well"),
        ],
    );
    request.sampling.max_tokens = Some(2000);
    request.sampling.temperature = Some(0.9);
    request.sampling.top_k = Some(40);
    request.reasoning = Some(Reasoning {
        include: true,
        effort: Some(Effort::Medium),
    });

    let (body, _) = sent(&request).await;

    assert_eq!(
        body["thinking"],
        json!({"type": "enabled", "budget_tokens": 1024})
    );
    assert!(body.get("temperature").is_none(), "{body}");
    assert!(body.get("top_k").is_none(), "{body}");
    assert_eq!(body["messages"][1]["role"], "user");
}

#[tokio::test]
async fn a_newest_model_gets_an_effort_and_no_samplers() {
    let mut request = Request::new("claude-opus-5-5", vec![Message::text(Role::User, "hi")]);
    request.sampling.temperature = Some(0.7);
    request.sampling.top_p = Some(0.9);
    request.reasoning = Some(Reasoning {
        include: false,
        effort: Some(Effort::High),
    });

    let (body, _) = sent(&request).await;

    assert_eq!(body["thinking"], json!({"type": "adaptive"}));
    assert_eq!(body["output_config"], json!({"effort": "high"}));
    assert!(body.get("temperature").is_none() && body.get("top_p").is_none());
}

#[tokio::test]
async fn tool_calls_stream_in_and_go_back_as_tool_use_and_results() {
    let mut pieces = vec![
        data(
            json!({"type": "content_block_start", "index": 0, "content_block": {"type": "tool_use", "id": "toolu_1", "name": "roll", "input": {}}}),
        ),
        data(
            json!({"type": "content_block_delta", "index": 0, "delta": {"type": "input_json_delta", "partial_json": "{\"sides\":"}}),
        ),
        data(
            json!({"type": "content_block_delta", "index": 0, "delta": {"type": "input_json_delta", "partial_json": " 20}"}}),
        ),
    ];
    pieces.push(data(
        json!({"type": "message_delta", "delta": {"stop_reason": "tool_use"}, "usage": {"output_tokens": 9}}),
    ));
    let fake = Fake::start(Answer::Stream(pieces)).await;
    let call = ToolCall {
        id: "toolu_0".to_owned(),
        name: "roll".to_owned(),
        arguments: "{\"sides\": 6}".to_owned(),
    };
    let mut request = Request::new(
        MODEL,
        vec![
            Message::text(Role::User, "roll"),
            Message {
                tool_calls: vec![call],
                ..Message::text(Role::Assistant, "")
            },
            Message {
                tool_call_id: Some("toolu_0".to_owned()),
                ..Message::text(Role::Tool, "4")
            },
        ],
    );
    request.tools = vec![Tool {
        name: "roll".to_owned(),
        description: "Rolls dice.".to_owned(),
        parameters: json!({"type": "object"}),
    }];

    let events = drain(&client(&fake), &request).await.expect("a reply");

    assert!(events.contains(&Event::ToolCalls(vec![ToolCall {
        id: "toolu_1".to_owned(),
        name: "roll".to_owned(),
        arguments: "{\"sides\": 20}".to_owned(),
    }])));
    let body: Value = serde_json::from_str(&fake.body()).expect("JSON");
    assert_eq!(
        body["messages"][1]["content"],
        json!([{"type": "tool_use", "id": "toolu_0", "name": "roll", "input": {"sides": 6}}])
    );
    assert_eq!(
        body["messages"][2],
        json!({"role": "user", "content": [{"type": "tool_result", "tool_use_id": "toolu_0", "content": "4"}]})
    );
}

#[tokio::test]
async fn a_bad_key_and_a_mid_stream_error_say_what_failed() {
    let fake = Fake::start(Answer::Body(
        401,
        json!({"type": "error", "error": {"type": "authentication_error", "message": "invalid x-api-key"}})
            .to_string(),
    ))
    .await;
    let request = Request::new(MODEL, vec![Message::text(Role::User, "hi")]);
    let failed = drain(&client(&fake), &request).await;
    assert!(matches!(failed, Err(ProviderError::BadKey)), "{failed:?}");

    let fake = Fake::start(Answer::Stream(vec![data(
        json!({"type": "error", "error": {"type": "overloaded_error", "message": "Overloaded"}}),
    )]))
    .await;
    let failed = drain(&client(&fake), &request).await;
    assert!(
        matches!(&failed, Err(ProviderError::Upstream { message, .. }) if message == "Overloaded"),
        "{failed:?}"
    );
}

#[tokio::test]
async fn lists_the_models_with_their_names() {
    let fake = Fake::start(Answer::Body(
        200,
        json!({"data": [{"id": "claude-opus-5-5", "display_name": "Claude Opus 5.5", "type": "model"}]})
            .to_string(),
    ))
    .await;

    let models = taverne::provider::backend::Backend::models(&client(&fake))
        .await
        .expect("a list");

    assert_eq!(models.len(), 1);
    assert_eq!(models[0].id, "claude-opus-5-5");
    assert_eq!(models[0].name, "Claude Opus 5.5");
    assert_eq!(models[0].context_length, 200_000);
    assert!(models[0].inputs.image);
    assert!(fake.head().starts_with("GET /api/v1/models?limit=1000 "));
}

#[tokio::test]
async fn successive_turns_mark_the_previous_user_blocks_after_merging_system_notes() {
    let mut request = Request::new(MODEL, vec![Message::text(Role::System, "Card.")]);
    request.caching = Caching {
        at_depth: Some(2),
        system_prompt: true,
        lifetime: Lifetime::FiveMinutes,
    };
    let mark = json!({"type":"ephemeral", "ttl":"5m"});
    for turn in 0..16 {
        request
            .messages
            .push(Message::text(Role::User, format!("Question {turn}.")));
        request.messages.push(Message::text(Role::System, "Note."));
        let (body, _) = sent(&request).await;
        assert_eq!(body["system"][0]["cache_control"], mark);
        let history = body["messages"].as_array().unwrap();
        assert_eq!(history.len(), 2 * turn + 1);
        for (index, message) in history.iter().enumerate() {
            let blocks = message["content"].as_array().unwrap();
            assert!(blocks[0].get("cache_control").is_none());
            if matches!(2 * turn - index, 2 | 4) {
                assert_eq!(blocks[1]["text"], "Note.");
                assert_eq!(blocks[1]["cache_control"], mark);
            } else {
                assert!(
                    blocks
                        .iter()
                        .all(|block| block.get("cache_control").is_none())
                );
            }
        }
        request
            .messages
            .push(Message::text(Role::Assistant, format!("Answer {turn}.")));
    }
}
