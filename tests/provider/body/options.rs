//! The request options a chat completion preset adds beyond its samplers, as
//! OpenRouter receives them.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use taverne::provider::backend::{Effort, Message, Reasoning, Role, Verbosity};

use crate::fake::{Answer, Fake, ask, drain};

const DONE: &str = "data: [DONE]\n\n";

async fn body_of(request: &taverne::provider::backend::Request) -> Value {
    let fake = Fake::start(Answer::Stream(vec![DONE.to_owned()])).await;
    drain(&fake.client(), request).await.expect("a reply");
    serde_json::from_str(&fake.body()).expect("a JSON body")
}

#[tokio::test]
async fn sends_a_message_name_beside_its_role() {
    let mut request = ask("hi");
    request.messages.push(Message {
        name: Some("Zoe".to_owned()),
        ..Message::text(Role::Assistant, "Still dry.")
    });
    let body = body_of(&request).await;
    assert_eq!(
        body["messages"],
        json!([
            {"role": "user", "content": "hi"},
            {"role": "assistant", "content": "Still dry.", "name": "Zoe"},
        ])
    );
}

#[tokio::test]
async fn sends_the_logit_bias_keyed_by_token_id() {
    let mut request = ask("hi");
    request.logit_bias = BTreeMap::from([(1_234, -50.0), (99, 25.0)]);
    let body = body_of(&request).await;
    assert_eq!(body["logit_bias"], json!({"99": 25.0, "1234": -50.0}));
}

#[tokio::test]
async fn keeps_the_reasoning_out_of_the_reply_when_it_is_not_shown() {
    let mut request = ask("hi");
    request.reasoning = Some(Reasoning {
        include: false,
        effort: Some(Effort::None),
    });
    let body = body_of(&request).await;
    assert_eq!(
        body["reasoning"],
        json!({"exclude": true, "effort": "none"})
    );
    assert_eq!(body["include_reasoning"], false);
}

#[tokio::test]
async fn sends_the_verbosity() {
    let mut request = ask("hi");
    request.verbosity = Some(Verbosity::Low);
    let body = body_of(&request).await;
    assert_eq!(body["verbosity"], "low");
}

#[tokio::test]
async fn asks_for_a_web_search_through_the_web_plugin() {
    let mut request = ask("hi");
    request.web_search = true;
    let body = body_of(&request).await;
    assert_eq!(body["plugins"], json!([{"id": "web"}]));
}

#[tokio::test]
async fn turns_middle_out_on_and_off() {
    let mut request = ask("hi");
    request.middle_out = Some(true);
    assert_eq!(body_of(&request).await["transforms"], json!(["middle-out"]));
    request.middle_out = Some(false);
    assert_eq!(body_of(&request).await["transforms"], json!([]));
}

#[tokio::test]
async fn sends_none_of_these_unasked() {
    let body = body_of(&ask("hi")).await;
    for key in ["logit_bias", "verbosity", "plugins", "transforms"] {
        assert_eq!(body.get(key), None, "{key}");
    }
}
