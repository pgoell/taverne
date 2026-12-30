use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use axum::routing::post;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use taverne::api::app::router;
use taverne::api::guard::Hosts;
use taverne::api::state::Shared;
use taverne::format::card::Card;
use taverne::store::characters::Characters;
use taverne::store::data_dir::DataDir;
use taverne::store::settings::secrets::Secrets;
use tokio::net::TcpListener;
use tower::ServiceExt;

struct Scratch {
    root: PathBuf,
    data: DataDir,
}

impl Scratch {
    fn new(label: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "taverne-discover-{}-{label}-{id}",
            std::process::id()
        ));
        drop(fs::remove_dir_all(&root));
        fs::create_dir_all(&root).expect("scratch dir");
        let data = DataDir::open(&root).expect("data dir");
        Self { root, data }
    }

    fn seed_card(&self, name: &str, creator: &str, tags: &[&str], desc: &str, fav: bool) -> String {
        let mut card = Card {
            name: name.to_owned(),
            creator: creator.to_owned(),
            tags: tags.iter().map(|t| (*t).to_owned()).collect(),
            description: desc.to_owned(),
            first_mes: format!("Hello from {name}."),
            ..Card::default()
        };
        card.extensions.fav = fav;
        Characters::new(self.data.clone())
            .create(&card, None)
            .expect("create card")
            .stem
    }

    fn shared(&self, models_base: &str) -> Shared {
        Shared::new(self.data.clone(), models_base)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.root));
    }
}

async fn send(app: Router, request: Request<Body>) -> (StatusCode, Value) {
    let answer = app.oneshot(request).await.unwrap();
    let status = answer.status();
    let bytes = answer.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap())
}

fn json_req(method: &str, uri: &str, payload: &Value) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(payload.to_string()))
        .unwrap()
}

fn get_req(uri: &str) -> Request<Body> {
    Request::builder().uri(uri).body(Body::empty()).unwrap()
}

#[tokio::test]
async fn recommender_ranks_by_taste_persists_pass_and_supports_undo() {
    let scratch = Scratch::new("rank-undo");
    let fav_cyber = scratch.seed_card(
        "Vex",
        "NoirAuthor",
        &["cyberpunk", "noir", "detective"],
        "A rain-soaked neon cyberpunk detective solving corporate conspiracies in megacity slums.",
        true,
    );
    let match_cyber = scratch.seed_card(
        "Kael",
        "NoirAuthor",
        &["cyberpunk", "detective", "sci-fi"],
        "An augmented cyberpunk investigator chasing rogue AI syndicates across neon alleys.",
        false,
    );
    let fantasy = scratch.seed_card(
        "Pip",
        "CozyAuthor",
        &["cozy", "fantasy", "baking"],
        "A cheerful village baker making cinnamon pastries beside a sunny meadow.",
        false,
    );

    let shared = scratch.shared("http://127.0.0.1:1/api/v1");
    let app = || router(shared.clone(), Hosts::default());

    let (status, deck) = send(
        app(),
        json_req(
            "POST",
            "/api/discover/deck",
            &json!({
                "filter": "all",
                "mode": "for_you",
                "session_id": "s1",
                "seed": 7,
                "exclude": [&fav_cyber],
                "limit": 10
            }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let cards = deck["cards"].as_array().unwrap();
    assert_eq!(cards.len(), 2);
    assert_eq!(cards[0]["stem"], match_cyber);
    assert!(
        cards[0]["reason"]
            .as_str()
            .unwrap()
            .contains("Similar to Vex"),
        "expected anchor explanation, got {:?}",
        cards[0]["reason"]
    );

    let (status, rec) = send(
        app(),
        json_req(
            "POST",
            "/api/discover/events",
            &json!({
                "stem": &match_cyber,
                "action": "pass",
                "session_id": "s1",
                "dwell_ms": 900,
                "scrolled": false
            }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let event_id = rec["id"].as_i64().unwrap();
    assert!(event_id > 0);

    let (_, after_pass) = send(
        app(),
        json_req(
            "POST",
            "/api/discover/deck",
            &json!({
                "filter": "all",
                "mode": "for_you",
                "session_id": "s2",
                "seed": 7,
                "exclude": [&fav_cyber],
                "limit": 10
            }),
        ),
    )
    .await;
    assert_eq!(after_pass["cards"][0]["stem"], fantasy);

    let (status, undone) = send(
        app(),
        json_req(
            "POST",
            &format!("/api/discover/events/{event_id}/undo"),
            &json!({}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(undone["undone"], true);

    let (_, after_undo) = send(
        app(),
        json_req(
            "POST",
            "/api/discover/deck",
            &json!({
                "filter": "all",
                "mode": "for_you",
                "session_id": "s2",
                "seed": 7,
                "exclude": [&fav_cyber],
                "limit": 10
            }),
        ),
    )
    .await;
    assert_eq!(after_undo["cards"][0]["stem"], match_cyber);

    let (status, reset) = send(app(), json_req("POST", "/api/discover/reset", &json!({}))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(reset["cleared"], 1);
}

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
