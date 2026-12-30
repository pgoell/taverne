use serde_json::json;

use taverne::provider::backend::Backend;
use taverne::provider::chat::openrouter::client::{BASE, Client};
use taverne::provider::error::ProviderError;
use taverne::provider::key::Key;

use crate::fake::{Answer, Fake};

fn about(price: f64, expected: f64) -> bool {
    (price - expected).abs() < f64::EPSILON
}

#[tokio::test]
async fn lists_the_models_with_context_size_and_price() {
    let catalog = json!({"data": [
        {
            "id": "openai/gpt-4o-mini",
            "name": "OpenAI: GPT-4o-mini",
            "context_length": 128_000,
            "pricing": {"prompt": "0.00000015", "completion": "0.0000006", "image": "0"},
            "supported_parameters": ["temperature", "max_tokens"],
        },
        {
            "id": "a/model-with-gaps",
            "name": "Gaps",
            "context_length": null,
            "pricing": {},
            "supported_parameters": ["reasoning"],
        },
    ]});
    let fake = Fake::start(Answer::Body(200, catalog.to_string())).await;

    let models = fake.client().models().await.expect("the model list");

    assert_eq!(models.len(), 2);
    assert_eq!(models[0].id, "openai/gpt-4o-mini");
    assert_eq!(models[0].name, "OpenAI: GPT-4o-mini");
    assert_eq!(models[0].context_length, 128_000);
    assert!(!models[0].reasoning);
    assert!(about(models[0].price.prompt, 0.000_000_15));
    assert!(about(models[0].price.completion, 0.000_000_6));
    assert_eq!(models[1].context_length, 0);
    assert!(models[1].reasoning);
    assert!(about(models[1].price.prompt, 0.0));
}

#[tokio::test]
async fn asks_for_the_model_list_with_the_key() {
    let fake = Fake::start(Answer::Body(200, json!({"data": []}).to_string())).await;

    fake.client().models().await.expect("the model list");

    let head = fake.head();
    assert!(head.starts_with("GET /api/v1/models "), "{head}");
    assert!(
        head.to_lowercase().contains("authorization: bearer "),
        "{head}"
    );
}

#[tokio::test]
async fn a_rejected_key_fails_the_model_list_too() {
    let body = json!({"error": {"code": 401, "message": "No auth credentials"}});
    let fake = Fake::start(Answer::Body(401, body.to_string())).await;

    let error = fake.client().models().await.expect_err("a failure");

    assert!(matches!(error, ProviderError::BadKey), "{error:?}");
}

#[tokio::test]
async fn a_model_list_of_another_shape_is_a_protocol_failure() {
    let fake = Fake::start(Answer::Body(200, json!({"models": []}).to_string())).await;

    let error = fake.client().models().await.expect_err("a failure");

    assert!(matches!(error, ProviderError::Protocol { .. }), "{error:?}");
}

/// The model list needs no key, so this run shows the real API answering and
/// the price and context size it sends:
///
/// ```sh
/// cargo nextest run --run-ignored all -E 'test(reads_the_real_model_list)' --no-capture
/// ```
#[tokio::test]
#[ignore = "reaches the real OpenRouter API over the network"]
async fn reads_the_real_model_list() {
    let client = Client::new(Key::new("no key needed for this one"), BASE);

    let models = client.models().await.expect("the model list");

    println!("{} models", models.len());
    for model in models.iter().take(3) {
        println!("{model:?}");
    }
    assert!(models.iter().any(|model| model.context_length > 0));
    assert!(models.iter().any(|model| model.price.prompt > 0.0));
}
