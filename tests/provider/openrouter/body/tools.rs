//! Tools as OpenRouter receives them: offered with the request, and called
//! and answered in its messages.

use serde_json::{Value, json};

use taverne::provider::backend::{Message, Request, Role, Tool, ToolCall};

use crate::fake::{Answer, Fake, ask, drain};

const DONE: &str = "data: [DONE]\n\n";

async fn body_of(request: &Request) -> Value {
    let fake = Fake::start(Answer::Stream(vec![DONE.to_owned()])).await;
    drain(&fake.client(), request).await.expect("a reply");
    serde_json::from_str(&fake.body()).expect("a JSON body")
}

#[tokio::test]
async fn offers_each_tool_as_a_function_and_lets_the_model_choose() {
    let mut request = ask("roll for me");
    request.tools = vec![Tool {
        name: "roll_dice".to_owned(),
        description: "Rolls dice.".to_owned(),
        parameters: json!({"type": "object"}),
    }];
    let body = body_of(&request).await;
    assert_eq!(
        body["tools"],
        json!([{
            "type": "function",
            "function": {
                "name": "roll_dice",
                "description": "Rolls dice.",
                "parameters": {"type": "object"},
            },
        }])
    );
    assert_eq!(body["tool_choice"], "auto");
}

#[tokio::test]
async fn still_names_the_tools_when_the_model_may_call_none() {
    let mut request = ask("hi");
    request.tools = vec![Tool {
        name: "roll_dice".to_owned(),
        description: "Rolls dice.".to_owned(),
        parameters: json!({"type": "object"}),
    }];
    request.may_call = false;
    let body = body_of(&request).await;
    assert_eq!(body["tools"][0]["function"]["name"], "roll_dice");
    assert_eq!(body["tool_choice"], "none");
}

#[tokio::test]
async fn sends_the_calls_without_content_and_each_result_with_its_call() {
    let mut request = ask("roll for me");
    request.messages.push(Message {
        tool_calls: vec![ToolCall {
            id: "call_1".to_owned(),
            name: "roll_dice".to_owned(),
            arguments: "{\"formula\":\"d20\"}".to_owned(),
        }],
        ..Message::text(Role::Assistant, "")
    });
    request.messages.push(Message {
        tool_call_id: Some("call_1".to_owned()),
        ..Message::text(Role::Tool, "d20: 17")
    });
    let body = body_of(&request).await;
    assert_eq!(
        body["messages"],
        json!([
            {"role": "user", "content": "roll for me"},
            {"role": "assistant", "tool_calls": [{
                "id": "call_1",
                "type": "function",
                "function": {"name": "roll_dice", "arguments": "{\"formula\":\"d20\"}"},
            }]},
            {"role": "tool", "content": "d20: 17", "tool_call_id": "call_1"},
        ])
    );
}

#[tokio::test]
async fn offers_no_tools_unasked() {
    let body = body_of(&ask("hi")).await;
    assert_eq!(body.get("tools"), None);
    assert_eq!(body.get("tool_choice"), None);
}

#[tokio::test]
async fn suppresses_reasoning_during_tool_result_continuation_rounds() {
    use taverne::provider::backend::{Effort, Reasoning};

    let mut request = ask("check");
    request.reasoning = Some(Reasoning {
        include: true,
        effort: Some(Effort::Medium),
    });
    request.messages.push(Message {
        tool_calls: vec![ToolCall {
            id: "c1".to_owned(),
            name: "read_character".to_owned(),
            arguments: "{}".to_owned(),
        }],
        ..Message::text(Role::Assistant, "")
    });
    request.messages.push(Message {
        tool_call_id: Some("c1".to_owned()),
        ..Message::text(Role::Tool, "{}")
    });
    let body = body_of(&request).await;
    assert_eq!(body.get("reasoning"), None);
    assert_eq!(body.get("include_reasoning"), None);
}
