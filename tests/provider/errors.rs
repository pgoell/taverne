use serde_json::{Value, json};

use taverne::provider::error::ProviderError;
use taverne::provider::key::Key;
use taverne::provider::openrouter::client::Client;

use crate::fake::{Answer, Fake, KEY, ask, data, drain};

async fn failure(status: u16, body: Value) -> ProviderError {
    let fake = Fake::start(Answer::Body(status, body.to_string())).await;
    drain(&fake.client(), &ask("hi"))
        .await
        .expect_err("a failure")
}

fn says(error: &ProviderError, advice: &str) {
    let said = error.to_string();
    assert!(said.contains(advice), "{said}");
}

#[tokio::test]
async fn a_rejected_key_says_to_check_the_environment() {
    let error = failure(
        401,
        json!({"error": {"code": 401, "message": "No auth credentials"}}),
    )
    .await;

    assert!(matches!(error, ProviderError::BadKey), "{error:?}");
    says(&error, "check the key in the environment");
}

#[tokio::test]
async fn an_empty_account_says_to_add_credit() {
    let error = failure(
        402,
        json!({"error": {"code": 402, "message": "Insufficient credits"}}),
    )
    .await;

    assert!(matches!(error, ProviderError::NoCredit), "{error:?}");
    says(&error, "add credit");
}

#[tokio::test]
async fn a_rate_limit_says_to_wait() {
    let error = failure(
        429,
        json!({"error": {"code": 429, "message": "Rate limit exceeded"}}),
    )
    .await;

    assert!(matches!(error, ProviderError::RateLimit), "{error:?}");
    says(&error, "wait");
}

#[tokio::test]
async fn a_model_that_is_gone_names_it() {
    let error = failure(
        404,
        json!({"error": {"code": 404, "message": "No endpoints found"}}),
    )
    .await;

    assert!(
        matches!(error, ProviderError::ModelGone { .. }),
        "{error:?}"
    );
    says(&error, "openai/gpt-4o-mini");
}

#[tokio::test]
async fn a_model_the_provider_reports_as_missing_counts_as_gone() {
    let error = failure(
        400,
        json!({"error": {"code": 400, "message": "openai/gpt-4o-mini is not a valid model ID"}}),
    )
    .await;

    assert!(
        matches!(error, ProviderError::ModelGone { .. }),
        "{error:?}"
    );
}

#[tokio::test]
async fn refused_content_gives_the_reasons() {
    let error = failure(
        403,
        json!({"error": {
            "code": 403,
            "message": "Input flagged",
            "metadata": {"reasons": ["violence", "minors"], "flagged_input": "..."},
        }}),
    )
    .await;

    assert!(matches!(error, ProviderError::Refused { .. }), "{error:?}");
    says(&error, "violence, minors");
}

#[tokio::test]
async fn a_rejected_request_repeats_what_the_provider_said() {
    let error = failure(
        400,
        json!({"error": {"code": 400, "message": "temperature must be at most 2"}}),
    )
    .await;

    assert!(
        matches!(error, ProviderError::BadRequest { .. }),
        "{error:?}"
    );
    says(&error, "temperature must be at most 2");
}

#[tokio::test]
async fn a_failing_upstream_keeps_its_status() {
    let error = failure(
        503,
        json!({"error": {"code": 503, "message": "No provider available"}}),
    )
    .await;

    assert!(
        matches!(
            error,
            ProviderError::Upstream {
                code: Some(503),
                ..
            }
        ),
        "{error:?}"
    );
    says(&error, "503");
}

#[tokio::test]
async fn a_chunk_that_is_not_json_is_a_protocol_failure() {
    let fake = Fake::start(Answer::Stream(vec!["data: {not json}\n\n".to_owned()])).await;

    let error = drain(&fake.client(), &ask("hi"))
        .await
        .expect_err("a failure");

    assert!(matches!(error, ProviderError::Protocol { .. }), "{error:?}");
}

#[tokio::test]
async fn a_server_that_is_not_there_is_a_transport_failure() {
    let client = Client::new(Key::new(KEY), "http://127.0.0.1:1");

    let error = drain(&client, &ask("hi")).await.expect_err("a failure");

    assert!(matches!(error, ProviderError::Transport(_)), "{error:?}");
}

#[test]
fn a_key_redacts_itself() {
    let key = Key::new(KEY);

    assert_eq!(key.to_string(), "<redacted>");
    assert_eq!(format!("{key:?}"), "Key(<redacted>)");
}

#[test]
fn a_missing_key_names_the_variable_to_set() {
    let error = Key::from_env("TAVERNE_A_VARIABLE_NOBODY_SETS").expect_err("a failure");

    assert!(matches!(error, ProviderError::NoKey { .. }), "{error:?}");
    says(&error, "TAVERNE_A_VARIABLE_NOBODY_SETS");
}

#[tokio::test]
async fn no_failure_shows_the_key() {
    let echoed =
        json!({"error": {"code": 400, "message": format!("your key {KEY} sent a bad field")}});
    let html = Fake::start(Answer::Body(
        502,
        format!("<html>a gateway saw Authorization: Bearer {KEY}</html>"),
    ))
    .await;
    let mid_reply = Fake::start(Answer::Stream(vec![data(json!({
        "error": {"code": 500, "message": format!("upstream saw {KEY}")},
        "choices": [{"delta": {}, "finish_reason": "error"}],
    }))]))
    .await;
    let failures = vec![
        failure(400, echoed).await,
        failure(
            401,
            json!({"error": {"code": 401, "message": "No auth credentials"}}),
        )
        .await,
        failure(
            402,
            json!({"error": {"code": 402, "message": "Insufficient credits"}}),
        )
        .await,
        failure(
            403,
            json!({"error": {"code": 403, "message": "Input flagged"}}),
        )
        .await,
        failure(
            404,
            json!({"error": {"code": 404, "message": "No endpoints found"}}),
        )
        .await,
        failure(
            429,
            json!({"error": {"code": 429, "message": "Rate limited"}}),
        )
        .await,
        failure(
            503,
            json!({"error": {"code": 503, "message": "No provider"}}),
        )
        .await,
        drain(&html.client(), &ask("hi"))
            .await
            .expect_err("a failure"),
        drain(&mid_reply.client(), &ask("hi"))
            .await
            .expect_err("a failure"),
        drain(
            &Client::new(Key::new(KEY), "http://127.0.0.1:1"),
            &ask("hi"),
        )
        .await
        .expect_err("a failure"),
        Key::from_env("TAVERNE_A_VARIABLE_NOBODY_SETS").expect_err("a failure"),
    ];

    for failure in failures {
        assert!(!failure.to_string().contains(KEY), "{failure}");
        assert!(!format!("{failure:?}").contains(KEY), "{failure:?}");
    }
}
