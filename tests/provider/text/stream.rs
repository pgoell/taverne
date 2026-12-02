use futures_util::StreamExt;
use serde_json::{Value, json};

use taverne::provider::backend::{Event, Finish};
use taverne::provider::chat::openrouter::client::{BASE, KEY_VAR};
use taverne::provider::error::ProviderError;
use taverne::provider::key::Key;
use taverne::provider::text::client::{Client, Completion, Endpoint};

use crate::fake::{Answer, Fake, KEY, collect, data};
use crate::text::{DONE, KINDS, ask, ended, said};

#[tokio::test]
async fn streams_a_completion_from_openrouter() {
    let pieces = vec![
        ": OPENROUTER PROCESSING\n\n".to_owned(),
        "data: {\"choices\":[{\"text\":\"Hel".to_owned(),
        "lo\"}]}\n\n".to_owned(),
        ended(" there"),
        DONE.to_owned(),
    ];
    let fake = Fake::start(Answer::Stream(pieces)).await;

    let reply = fake
        .text(Endpoint::OpenRouter, Some(KEY))
        .reply(&ask("Once upon"))
        .await
        .expect("a completion");
    let events = collect(reply.events).await.expect("the text");

    assert_eq!(
        events,
        vec![
            Event::Text("Hello".to_owned()),
            Event::Text(" there".to_owned()),
            Event::Finish(Finish::Stop),
        ]
    );
    let head = fake.head();
    assert!(head.starts_with("POST /api/v1/completions "), "{head}");
    assert!(head.contains(&format!("Bearer {KEY}")), "{head}");
    assert!(head.to_lowercase().contains("x-title: taverne"), "{head}");
    let body: Value = serde_json::from_str(&fake.body()).expect("a JSON body");
    assert_eq!(body["model"], "mistralai/mistral-7b-instruct");
    assert_eq!(body["prompt"], "Once upon");
    assert_eq!(body["stream"], true);
}

#[tokio::test]
async fn streams_a_completion_from_an_openai_style_server() {
    let pieces = vec![said("Hel"), said("lo"), ended("!"), DONE.to_owned()];
    let fake = Fake::start(Answer::Stream(pieces)).await;

    let reply = fake
        .text(Endpoint::LlamaCpp, None)
        .reply(&ask("Once upon"))
        .await
        .expect("a completion");
    let events = collect(reply.events).await.expect("the text");

    assert_eq!(
        events,
        vec![
            Event::Text("Hel".to_owned()),
            Event::Text("lo".to_owned()),
            Event::Text("!".to_owned()),
            Event::Finish(Finish::Stop),
        ]
    );
    let head = fake.head().to_lowercase();
    assert!(head.starts_with("post /api/v1/completions "), "{head}");
    assert!(!head.contains("authorization"), "{head}");
    assert!(!head.contains("x-title"), "{head}");
}

#[tokio::test]
async fn cuts_the_completion_at_a_stop_string_and_stops_the_request() {
    let mut pieces = vec![said("Hello there.\nUser: say more")];
    pieces.extend(std::iter::repeat_n(said("and more"), 60));
    let fake = Fake::start(Answer::Stream(pieces)).await;
    let mut completion = ask("Once upon");
    completion.samplers.common.stop = vec!["\nUser:".to_owned()];

    let reply = fake
        .text(Endpoint::OpenRouter, Some(KEY))
        .reply(&completion)
        .await
        .expect("a completion");
    let events = collect(reply.events).await.expect("the text");

    assert_eq!(
        events,
        vec![
            Event::Text("Hello there.".to_owned()),
            Event::Finish(Finish::Stop),
        ]
    );
    let body: Value = serde_json::from_str(&fake.body()).expect("a JSON body");
    assert_eq!(body["stop"], json!(["\nUser:"]));
    assert!(fake.client_left().await, "the server kept writing");
    assert!(fake.written() < 61, "the whole completion went out anyway");
}

#[tokio::test]
async fn cuts_a_stop_string_split_across_chunks() {
    let pieces = vec![said("Hello."), said("\nUs"), said("er: more"), ended("")];
    let fake = Fake::start(Answer::Stream(pieces)).await;
    let mut completion = ask("Once upon");
    completion.samplers.common.stop = vec!["\nUser:".to_owned()];

    let reply = fake
        .text(Endpoint::LlamaCpp, None)
        .reply(&completion)
        .await
        .expect("a completion");
    let events = collect(reply.events).await.expect("the text");

    assert_eq!(
        events,
        vec![
            Event::Text("Hello.".to_owned()),
            Event::Finish(Finish::Stop),
        ]
    );
}

#[tokio::test]
async fn reports_a_failure_that_arrives_mid_completion() {
    for endpoint in KINDS {
        let pieces = vec![
            said("half"),
            data(json!({
                "error": {"code": 429, "message": "rate limit exceeded"},
                "choices": [{"text": "", "finish_reason": "error"}],
            })),
            DONE.to_owned(),
        ];
        let fake = Fake::start(Answer::Stream(pieces)).await;

        let reply = fake
            .text(endpoint, Some(KEY))
            .reply(&ask("Once upon"))
            .await
            .expect("a completion");
        let mut events = reply.events;

        let first = events.next().await.expect("an event").expect("text");
        assert_eq!(first, Event::Text("half".to_owned()), "{endpoint:?}");
        let error = events
            .next()
            .await
            .expect("an event")
            .expect_err("a failure");
        assert!(
            matches!(error, ProviderError::RateLimit),
            "{endpoint:?}: {error:?}"
        );
        assert!(
            events.next().await.is_none(),
            "{endpoint:?}: the completion goes on past a failure"
        );
    }
}

#[tokio::test]
async fn stops_the_request_when_the_caller_drops_the_completion() {
    for endpoint in KINDS {
        let mut pieces = vec![said("first")];
        pieces.extend(std::iter::repeat_n(said("more"), 60));
        let fake = Fake::start(Answer::Stream(pieces)).await;

        let reply = fake
            .text(endpoint, Some(KEY))
            .reply(&ask("Once upon"))
            .await
            .expect("a completion");
        let mut events = reply.events;
        let first = events.next().await.expect("an event").expect("text");
        assert_eq!(first, Event::Text("first".to_owned()), "{endpoint:?}");
        drop(events);

        assert!(
            fake.client_left().await,
            "{endpoint:?}: the server kept writing"
        );
        assert!(
            fake.written() < 61,
            "{endpoint:?}: the whole completion went out anyway"
        );
    }
}

/// The one run against the real API. It needs a key in the environment and
/// spends a few tokens on a cheap completion model:
///
/// ```sh
/// OPENROUTER_API_KEY=sk-or-... cargo nextest run --run-ignored all -E 'test(reaches_the_real_completions_api)' --no-capture
/// ```
#[tokio::test]
#[ignore = "needs OPENROUTER_API_KEY and spends a few tokens"]
async fn reaches_the_real_completions_api() {
    let key = Key::from_env(KEY_VAR).expect("a key");
    let client = Client::new(Endpoint::OpenRouter, BASE, Some(key));

    let mut completion = Completion::new(
        "mistralai/mistral-7b-instruct",
        "The tavern door swings open and",
    );
    completion.samplers.common.max_tokens = Some(24);
    completion.samplers.common.temperature = Some(0.0);
    completion.samplers.common.stop = vec!["\n\n".to_owned()];
    completion.samplers.typical_p = Some(0.95);
    let reply = client.reply(&completion).await.expect("a completion");

    println!("left out: {:?}", reply.dropped);
    let events = collect(reply.events).await.expect("the text");
    println!("{events:#?}");
    let text: String = events
        .iter()
        .filter_map(|event| match event {
            Event::Text(text) => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert!(!text.is_empty(), "the completion held no text");
}

#[tokio::test]
async fn a_rejected_request_fails_before_any_event() {
    for endpoint in KINDS {
        let body = json!({"error": {"code": 404, "message": "model not found"}});
        let fake = Fake::start(Answer::Body(404, body.to_string())).await;

        let error = fake
            .text(endpoint, Some(KEY))
            .reply(&ask("Once upon"))
            .await
            .expect_err("a failure");

        assert!(
            matches!(&error, ProviderError::ModelGone { model } if model == "mistralai/mistral-7b-instruct"),
            "{endpoint:?}: {error:?}"
        );
    }
}
