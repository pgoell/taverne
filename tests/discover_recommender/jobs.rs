use std::time::Duration;

use axum::Router;
use axum::http::{HeaderMap, StatusCode, header};
use axum::routing::post;
use serde_json::{Value, json};
use taverne::api::app::router;
use taverne::api::guard::Hosts;
use taverne::api::state::Shared;
use taverne::store::characters::Characters;
use taverne::store::settings::secrets::Secrets;
use tokio::net::TcpListener;

use crate::{Scratch, get_req, json_req, send};

async fn start_mock_openrouter() -> String {
    let mock = Router::new()
        .route(
            "/embeddings",
            post(|axum::Json(body): axum::Json<Value>| async move {
                let inputs = body["input"].as_array().cloned().unwrap_or_default();
                let data: Vec<Value> = inputs
                    .iter()
                    .enumerate()
                    .map(|(index, text)| {
                        let raw = text.as_str().unwrap_or("");
                        let cyber = if raw.to_lowercase().contains("cyber") {
                            1.0
                        } else {
                            0.1
                        };
                        let cozy = if raw.to_lowercase().contains("baker") {
                            1.0
                        } else {
                            0.1
                        };
                        json!({"index": index, "embedding": [cyber, cozy, 0.5]})
                    })
                    .collect();
                axum::Json(json!({"data": data}))
            }),
        )
        .route(
            "/chat/completions",
            post(|axum::Json(body): axum::Json<Value>| async move {
                assert_eq!(body["reasoning"]["effort"], "none");
                let prompt = body["messages"][1]["content"].as_str().unwrap_or("");
                let mut cards = Vec::new();
                for line in prompt.lines() {
                    if let Some(rest) = line.strip_prefix("=== CARD id=")
                        && let Ok(id) = rest.trim_end_matches(" ===").trim().parse::<usize>()
                    {
                        cards.push(json!({
                            "id": id,
                            "tags": ["cyberpunk", "noir", "detective"],
                            "summary": format!("Sharp hook for card {id}.")
                        }));
                    }
                }
                let content = json!({"cards": cards}).to_string();
                let chunk = json!({
                    "choices": [{
                        "delta": {"content": content},
                        "finish_reason": "stop"
                    }]
                });
                let sse = format!("data: {chunk}\n\ndata: [DONE]\n\n");
                ([(header::CONTENT_TYPE, "text/event-stream")], sse)
            }),
        );

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, mock).await.unwrap();
    });
    format!("http://{addr}")
}

async fn wait_for_job_done(shared: &Shared) -> Value {
    for _ in 0..80 {
        let (status, info) = send(
            router(shared.clone(), Hosts::default()),
            get_req("/api/discover/status"),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        if !info["job"]["running"].as_bool().unwrap_or(false) {
            return info;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("background discover job did not finish in time");
}

#[tokio::test]
async fn background_embed_and_glm_retag_jobs_enrich_deck_and_cards() {
    let scratch = Scratch::new("embed-retag");
    let stem = scratch.seed_card(
        "Nova",
        "TestAuthor",
        &["legacy-tag"],
        "A cyberpunk courier navigating neon rooftops.",
        false,
    );
    let mut secrets = Secrets::read(&scratch.data).unwrap();
    secrets.add("api_key_openrouter", "sk-test-discover", "test");
    secrets.save(&scratch.data).unwrap();

    let base = start_mock_openrouter().await;
    let shared = scratch.shared(&base);
    let app = || router(shared.clone(), Hosts::default());

    let (status, job) = send(
        app(),
        json_req(
            "POST",
            "/api/discover/embed",
            &json!({"model": "qwen/qwen3-embedding-8b", "force": false}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(job["kind"], "embed");
    let info = wait_for_job_done(&shared).await;
    assert_eq!(info["embed_model"], "qwen/qwen3-embedding-8b");
    assert_eq!(info["embedded_cards"], 1);
    assert_eq!(info["estimate"]["embed_pending_cards"], 0);

    let (status, job) = send(
        app(),
        json_req(
            "POST",
            "/api/discover/retag",
            &json!({
                "model": "z-ai/glm-5.2",
                "apply_mode": "merge_card_tags",
                "only_missing": true
            }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(job["kind"], "retag");
    let info = wait_for_job_done(&shared).await;
    assert_eq!(info["ai_tagged_cards"], 1);
    assert_eq!(info["estimate"]["retag_pending_cards"], 0);

    let updated = Characters::new(scratch.data.clone()).read(&stem).unwrap();
    assert!(updated.card.tags.contains(&"legacy-tag".to_owned()));
    assert!(updated.card.tags.contains(&"cyberpunk".to_owned()));

    let (status, deck) = send(
        app(),
        json_req(
            "POST",
            "/api/discover/deck",
            &json!({"filter": "all", "mode": "for_you", "limit": 5}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(deck["embeddings_active"], true);
    assert_eq!(deck["ai_tags_active"], true);
    assert_eq!(deck["cards"][0]["stem"], stem);
    assert_eq!(deck["cards"][0]["summary"], "Sharp hook for card 1.");
}

#[tokio::test]
async fn replace_card_tags_preserves_existing_tags_when_model_returns_no_usable_tags() {
    let scratch = Scratch::new("empty-tags-guard");
    let stem = scratch.seed_card(
        "Alice",
        "TestAuthor",
        &["keep-me", "fantasy"],
        "A knight guarding an ancient library.",
        false,
    );
    let mut secrets = Secrets::read(&scratch.data).unwrap();
    secrets.add("api_key_openrouter", "sk-test-discover", "test");
    secrets.save(&scratch.data).unwrap();

    let mock = Router::new().route(
        "/chat/completions",
        post(|axum::Json(_body): axum::Json<Value>| async move {
            let content = json!({
                "cards": [{
                    "stem": "Alice",
                    "tags": ["奇幻", "恋爱"],
                    "summary": "Non-ASCII only."
                }]
            })
            .to_string();
            let chunk = json!({
                "choices": [{
                    "delta": {"content": content},
                    "finish_reason": "stop"
                }]
            });
            (
                [(header::CONTENT_TYPE, "text/event-stream")],
                format!("data: {chunk}\n\ndata: [DONE]\n\n"),
            )
        }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, mock).await.unwrap();
    });

    let shared = scratch.shared(&format!("http://{addr}"));
    let (status, _) = send(
        router(shared.clone(), Hosts::default()),
        json_req(
            "POST",
            "/api/discover/retag",
            &json!({
                "model": "z-ai/glm-5.2",
                "apply_mode": "replace_card_tags",
                "only_missing": true
            }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let info = wait_for_job_done(&shared).await;
    assert_eq!(info["job"]["done"], 0);
    assert_eq!(info["job"]["failed"], 1);
    assert_eq!(info["ai_tagged_cards"], 0);

    let card = Characters::new(scratch.data.clone()).read(&stem).unwrap();
    assert_eq!(card.card.tags, vec!["keep-me", "fantasy"]);
}

#[tokio::test]
async fn embed_override_respects_source_switch_and_clears_on_empty_model() {
    let scratch = Scratch::new("embed-override-scope");
    scratch.seed_card(
        "Orion",
        "TestAuthor",
        &["sci-fi"],
        "A starship navigator charting forgotten nebulae.",
        false,
    );
    let mut secrets = Secrets::read(&scratch.data).unwrap();
    secrets.add("api_key_openrouter", "sk-test-discover", "test");
    secrets.save(&scratch.data).unwrap();

    let base = start_mock_openrouter().await;
    let shared = scratch.shared(&base);
    let app = || router(shared.clone(), Hosts::default());

    let (status, _) = send(
        app(),
        json_req(
            "POST",
            "/api/discover/embed",
            &json!({"model": "qwen/qwen3-embedding-8b", "force": false}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let info = wait_for_job_done(&shared).await;
    assert_eq!(info["embed_model"], "qwen/qwen3-embedding-8b");

    let (status, _) = send(
        app(),
        json_req(
            "PUT",
            "/api/vectors/settings",
            &json!({
                "source": "vllm",
                "vllm_model": "BAAI/bge-m3",
                "alt_endpoint_url": &base
            }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, vllm_status) = send(app(), get_req("/api/discover/status")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(vllm_status["embed_model"], "BAAI/bge-m3");

    let (status, _) = send(
        app(),
        json_req(
            "PUT",
            "/api/vectors/settings",
            &json!({
                "source": "openrouter",
                "openrouter_model": "openai/text-embedding-3-small"
            }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, _) = send(
        app(),
        json_req(
            "POST",
            "/api/discover/embed",
            &json!({"model": "", "force": false}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let cleared = wait_for_job_done(&shared).await;
    assert_eq!(cleared["embed_model"], "openai/text-embedding-3-small");
}

#[tokio::test]
async fn an_alternative_openai_endpoint_never_receives_the_openai_key() {
    let scratch = Scratch::new("embed-alt-endpoint");
    scratch.seed_card("Lyra", "TestAuthor", &["sci-fi"], "A cartographer.", false);
    let mut secrets = Secrets::read(&scratch.data).unwrap();
    secrets.add("api_key_openai", "sk-openai-only", "test");
    secrets.save(&scratch.data).unwrap();

    let (seen, mut requests) = tokio::sync::mpsc::unbounded_channel();
    let mock = Router::new().route(
        "/v1/embeddings",
        post(move |headers: HeaderMap| async move {
            seen.send(headers).unwrap();
            axum::Json(json!({"data": [{"index": 0, "embedding": [1.0, 0.0]}]}))
        }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, mock).await.unwrap() });
    let shared = scratch.shared("http://127.0.0.1:1");
    let app = || router(shared.clone(), Hosts::default());

    let (status, _) = send(
        app(),
        json_req(
            "PUT",
            "/api/vectors/settings",
            &json!({"source": "openai", "use_alt_endpoint": true, "alt_endpoint_url": base}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, job) = send(
        app(),
        json_req("POST", "/api/discover/embed", &json!({"force": false})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{job}");
    let info = wait_for_job_done(&shared).await;

    let headers = requests.try_recv().expect("the endpoint was asked");
    assert!(!format!("{headers:?}").contains("sk-openai-only"));
    assert!(!headers.contains_key("authorization"), "{headers:?}");
    assert_eq!(info["embedded_cards"], 1, "{info}");
}

#[tokio::test]
async fn refused_embed_request_does_not_overwrite_saved_model() {
    let scratch = Scratch::new("embed-conflict-keeps-meta");
    scratch.seed_card(
        "Vega",
        "TestAuthor",
        &["sci-fi"],
        "An orbital mechanic repairing derelict relays.",
        false,
    );
    let mut secrets = Secrets::read(&scratch.data).unwrap();
    secrets.add("api_key_openrouter", "sk-test-discover", "test");
    secrets.save(&scratch.data).unwrap();

    let slow_mock = Router::new().route(
        "/embeddings",
        post(|axum::Json(body): axum::Json<Value>| async move {
            tokio::time::sleep(Duration::from_millis(200)).await;
            let count = body["input"].as_array().map_or(0, Vec::len);
            let data: Vec<Value> = (0..count)
                .map(|index| json!({"index": index, "embedding": [1.0, 0.0, 0.5]}))
                .collect();
            axum::Json(json!({"data": data}))
        }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, slow_mock).await.unwrap();
    });

    let shared = scratch.shared(&format!("http://{addr}"));
    let app = || router(shared.clone(), Hosts::default());

    let (status, _) = send(
        app(),
        json_req(
            "POST",
            "/api/discover/embed",
            &json!({"model": "qwen/qwen3-embedding-8b", "force": false}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (conflict, _) = send(
        app(),
        json_req(
            "POST",
            "/api/discover/embed",
            &json!({"model": "", "force": false}),
        ),
    )
    .await;
    assert_eq!(conflict, StatusCode::CONFLICT);

    let done = wait_for_job_done(&shared).await;
    assert_eq!(done["embed_model"], "qwen/qwen3-embedding-8b");
    assert_eq!(done["embedded_cards"], 1);
}
