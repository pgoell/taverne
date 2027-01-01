use std::fs;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use axum::Router;
use axum::body::Body;
use axum::extract::State;
use axum::http::{Request, StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tower::ServiceExt;

use taverne::api::app::router;
use taverne::api::guard::Hosts;
use taverne::api::state::Shared;
use taverne::extensions::translate::backend::{
    Backend as TranslateBackend, TranslateError, Translator,
};
use taverne::prompt::build::tools::set::Tools;
use taverne::provider::backend::{Backend, Message, Request as ChatRequest, Role, ToolCall};
use taverne::provider::chat::compatible::{Client as CompatibleClient, Dialect};
use taverne::provider::chat::openrouter::embeddings::Embeddings;
use taverne::provider::error::ProviderError;
use taverne::provider::http::{self, Policy};
use taverne::provider::key::Key;
use taverne::provider::text::client::{Client as TextClient, Completion, Endpoint};
use taverne::store::data_dir::DataDir;
use taverne::store::settings::file::Settings;

#[derive(Clone, Default)]
struct MockState {
    hits: Arc<AtomicUsize>,
    secret_hits: Arc<AtomicUsize>,
    base: String,
}

struct MockServer {
    base: String,
    hits: Arc<AtomicUsize>,
    secret_hits: Arc<AtomicUsize>,
    task: tokio::task::JoinHandle<()>,
}

impl MockServer {
    async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let base = format!("http://{addr}");
        let hits = Arc::new(AtomicUsize::new(0));
        let secret_hits = Arc::new(AtomicUsize::new(0));
        let state = MockState {
            hits: Arc::clone(&hits),
            secret_hits: Arc::clone(&secret_hits),
            base: base.clone(),
        };
        let app = Router::new()
            .route(
                "/v1/models",
                get(|State(s): State<MockState>| async move {
                    s.hits.fetch_add(1, Ordering::SeqCst);
                    axum::Json(json!({ "data": [{ "id": "local-model" }] }))
                }),
            )
            .route(
                "/v1/chat/completions",
                post(|State(s): State<MockState>| async move {
                    s.hits.fetch_add(1, Ordering::SeqCst);
                    (
                        [(header::CONTENT_TYPE, "text/event-stream")],
                        "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n",
                    )
                }),
            )
            .route(
                "/v1/completions",
                post(|State(s): State<MockState>| async move {
                    s.hits.fetch_add(1, Ordering::SeqCst);
                    (
                        [(header::CONTENT_TYPE, "text/event-stream")],
                        "data: {\"choices\":[{\"text\":\"ok\",\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n",
                    )
                }),
            )
            .route(
                "/v1/embeddings",
                post(|State(s): State<MockState>| async move {
                    s.hits.fetch_add(1, Ordering::SeqCst);
                    axum::Json(json!({
                        "data": [{ "index": 0, "embedding": [0.25, 0.75] }]
                    }))
                }),
            )
            .route(
                "/translate",
                post(|State(s): State<MockState>| async move {
                    s.hits.fetch_add(1, Ordering::SeqCst);
                    axum::Json(json!({ "translatedText": "bonjour" }))
                }),
            )
            .route(
                "/v1/audio/speech",
                post(|State(s): State<MockState>| async move {
                    s.hits.fetch_add(1, Ordering::SeqCst);
                    ([(header::CONTENT_TYPE, "audio/mpeg")], b"ID3test".to_vec())
                }),
            )
            .route(
                "/tool",
                post(|State(s): State<MockState>| async move {
                    s.hits.fetch_add(1, Ordering::SeqCst);
                    "tool-ok"
                }),
            )
            .route(
                "/redirect-loopback",
                get(|State(s): State<MockState>| async move {
                    (
                        StatusCode::FOUND,
                        [(header::LOCATION, format!("{}/secret", s.base))],
                    )
                }),
            )
            .route(
                "/redirect-localhost",
                get(|State(s): State<MockState>| async move {
                    let port = s.base.rsplit(':').next().unwrap_or("80");
                    (
                        StatusCode::FOUND,
                        [(header::LOCATION, format!("http://localhost:{port}/secret"))],
                    )
                }),
            )
            .route(
                "/redirect-metadata",
                get(|| async {
                    (
                        StatusCode::FOUND,
                        [(
                            header::LOCATION,
                            "http://169.254.169.254/latest/meta-data/",
                        )],
                    )
                }),
            )
            .route(
                "/redirect-mapped",
                get(|| async {
                    (
                        StatusCode::FOUND,
                        [(header::LOCATION, "http://[::ffff:127.0.0.1]/secret")],
                    )
                }),
            )
            .route(
                "/redirect-scheme",
                get(|| async { (StatusCode::FOUND, [(header::LOCATION, "file:///etc/passwd")]) }),
            )
            .route(
                "/redirect-loop",
                get(|State(s): State<MockState>| async move {
                    (
                        StatusCode::FOUND,
                        [(header::LOCATION, format!("{}/redirect-loop", s.base))],
                    )
                }),
            )
            .route(
                "/secret",
                get(|State(s): State<MockState>| async move {
                    s.secret_hits.fetch_add(1, Ordering::SeqCst);
                    "TOP_SECRET".into_response()
                }),
            )
            .with_state(state);
        let task = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        Self {
            base,
            hits,
            secret_hits,
            task,
        }
    }

    fn hits(&self) -> usize {
        self.hits.load(Ordering::SeqCst)
    }

    fn secret_hits(&self) -> usize {
        self.secret_hits.load(Ordering::SeqCst)
    }
}

impl Drop for MockServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

struct Scratch {
    root: PathBuf,
    data: DataDir,
}

impl Scratch {
    fn new(label: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("taverne-ssrf-{}-{label}-{id}", std::process::id()));
        drop(fs::remove_dir_all(&root));
        fs::create_dir_all(&root).expect("scratch dir");
        let data = DataDir::open(&root).expect("data dir");
        Self { root, data }
    }

    fn app(&self, policy: Policy) -> Router {
        router(
            Shared::new(self.data.clone(), "http://127.0.0.1:1/api/v1")
                .with_outbound_policy(policy),
            Hosts::default(),
        )
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.root));
    }
}

fn json_req(method: &str, uri: &str, payload: &Value) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(payload.to_string()))
        .unwrap()
}

fn sample_chat_request() -> ChatRequest {
    ChatRequest::new("local-model", vec![Message::text(Role::User, "hello")])
}

fn tool_settings(url: &str) -> Settings {
    let mut settings = Settings::parse("{}").expect("empty settings");
    settings.merge_at(
        &["extension_settings", "taverne"],
        json!({
            "tools": [{
                "name": "probe",
                "description": "probe endpoint",
                "url": url,
            }]
        })
        .as_object()
        .unwrap()
        .clone(),
    );
    settings
}

async fn configure_speech(app: Router, endpoint: &str) {
    let answer = app
        .oneshot(json_req(
            "PUT",
            "/api/speech/settings",
            &json!({
                "enabled": true,
                "currentProvider": "OpenAI Compatible",
                "OpenAI Compatible": {
                    "provider_endpoint": endpoint,
                    "model": "kokoro",
                },
            }),
        ))
        .await
        .unwrap();
    assert_eq!(answer.status(), StatusCode::OK);
}

#[tokio::test]
async fn public_only_blocks_direct_localhost_across_all_outbound_clients() {
    let mock = MockServer::start().await;
    let secret = "sk-secret-ssrf-test-987654321";
    let key = Key::new(secret);

    let custom = CompatibleClient::new(Dialect::Custom, key.clone(), format!("{}/v1", mock.base))
        .with_policy(Policy::PublicOnly);
    let models_err = custom.models().await.expect_err("models blocked");
    assert!(
        matches!(models_err, ProviderError::Blocked(_)),
        "{models_err:?}"
    );
    assert!(!models_err.to_string().contains(secret));

    let reply_err = custom
        .reply(&sample_chat_request())
        .await
        .err()
        .expect("reply blocked");
    assert!(
        matches!(reply_err, ProviderError::Blocked(_)),
        "{reply_err:?}"
    );
    assert!(!reply_err.to_string().contains(secret));

    let text = TextClient::new(
        Endpoint::LlamaCpp,
        format!("{}/v1", mock.base),
        Some(key.clone()),
    )
    .with_policy(Policy::PublicOnly);
    let text_err = text
        .reply(&Completion::new("local-model", "hello"))
        .await
        .expect_err("text completion blocked");
    assert!(
        matches!(text_err, ProviderError::Blocked(_)),
        "{text_err:?}"
    );
    assert!(!text_err.to_string().contains(secret));

    let embeddings = Embeddings::new(format!("{}/v1", mock.base), Some(key.clone()), "embed-1")
        .with_policy(Policy::PublicOnly);
    let embed_err = embeddings
        .embed(&["hello".to_owned()])
        .await
        .expect_err("embeddings blocked");
    assert!(
        matches!(embed_err, ProviderError::Blocked(_)),
        "{embed_err:?}"
    );
    assert!(!embed_err.to_string().contains(secret));

    let translator = Translator::new(TranslateBackend::Libre {
        url: format!("{}/translate", mock.base),
        key: Some(key.clone()),
    })
    .with_policy(Policy::PublicOnly);
    let translate_err = translator
        .translate("hello", "fr", Some("en"))
        .await
        .expect_err("libretranslate blocked");
    assert!(
        matches!(
            translate_err,
            TranslateError::Unreachable { ref reason, .. } if reason.contains("blocked")
        ),
        "{translate_err:?}"
    );
    assert!(!translate_err.to_string().contains(secret));

    let scratch = Scratch::new("speech-blocked");
    configure_speech(
        scratch.app(Policy::PublicOnly),
        &format!("{}/v1/audio/speech", mock.base),
    )
    .await;
    let speech_res = scratch
        .app(Policy::PublicOnly)
        .oneshot(json_req("POST", "/api/speech", &json!({ "text": "hello" })))
        .await
        .unwrap();
    assert_eq!(speech_res.status(), StatusCode::BAD_REQUEST);
    let speech_body = speech_res.into_body().collect().await.unwrap().to_bytes();
    let speech_text = String::from_utf8_lossy(&speech_body);
    assert!(speech_text.contains("blocked"), "{speech_text}");

    let tools = Tools::read(&tool_settings(&format!("{}/tool", mock.base)), None)
        .with_policy(Policy::PublicOnly);
    let ran = tools
        .run(
            &ToolCall {
                id: "call_1".to_owned(),
                name: "probe".to_owned(),
                arguments: "{}".to_owned(),
            },
            1,
        )
        .await;
    let tool_err = ran.error.expect("tool endpoint blocked");
    assert!(tool_err.contains("blocked"), "{tool_err}");

    assert_eq!(mock.hits(), 0, "no request may reach 127.0.0.1");
}

#[tokio::test]
async fn allow_private_keeps_localhost_working_across_all_outbound_clients() {
    let mock = MockServer::start().await;
    let key = Key::new("");

    let custom = CompatibleClient::new(Dialect::Custom, key, format!("{}/v1", mock.base))
        .with_policy(Policy::AllowPrivate);
    let models = custom.models().await.expect("models succeed");
    assert_eq!(models.len(), 1);
    assert_eq!(models[0].id, "local-model");

    let text = TextClient::new(Endpoint::LlamaCpp, format!("{}/v1", mock.base), None)
        .with_policy(Policy::AllowPrivate);
    text.reply(&Completion::new("local-model", "hello"))
        .await
        .expect("text completion succeeds");

    let embeddings = Embeddings::new(format!("{}/v1", mock.base), None, "embed-1")
        .with_policy(Policy::AllowPrivate);
    let vectors = embeddings
        .embed(&["hello".to_owned()])
        .await
        .expect("embeddings succeed");
    assert_eq!(vectors, vec![vec![0.25_f32, 0.75_f32]]);

    let translator = Translator::new(TranslateBackend::Libre {
        url: format!("{}/translate", mock.base),
        key: None,
    })
    .with_policy(Policy::AllowPrivate);
    let translated = translator
        .translate("hello", "fr", Some("en"))
        .await
        .expect("libretranslate succeeds");
    assert_eq!(translated, "bonjour");

    let scratch = Scratch::new("speech-allowed");
    configure_speech(
        scratch.app(Policy::AllowPrivate),
        &format!("{}/v1/audio/speech", mock.base),
    )
    .await;
    let speech_res = scratch
        .app(Policy::AllowPrivate)
        .oneshot(json_req("POST", "/api/speech", &json!({ "text": "hello" })))
        .await
        .unwrap();
    assert_eq!(speech_res.status(), StatusCode::OK);
    let audio = speech_res.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(&audio[..], b"ID3test");

    let tools = Tools::read(&tool_settings(&format!("{}/tool", mock.base)), None)
        .with_policy(Policy::AllowPrivate);
    let ran = tools
        .run(
            &ToolCall {
                id: "call_1".to_owned(),
                name: "probe".to_owned(),
                arguments: "{}".to_owned(),
            },
            1,
        )
        .await;
    assert_eq!(ran.error, None);
    assert_eq!(ran.invocation.result, "tool-ok");

    assert!(mock.hits() >= 6);
}

#[tokio::test]
async fn public_only_redirect_policy_blocks_private_and_metadata_hops() {
    let mock = MockServer::start().await;
    let client = http::Client::builder(Policy::AllowPrivate)
        .redirect(http::redirect_policy(Policy::PublicOnly))
        .build()
        .expect("redirect test client");

    for path in [
        "/redirect-loopback",
        "/redirect-localhost",
        "/redirect-metadata",
        "/redirect-mapped",
        "/redirect-loop",
    ] {
        let url = format!("{}{path}", mock.base);
        let err = client
            .get(&url)
            .expect("initial mock URL allowed")
            .send()
            .await
            .expect_err("redirect target must be blocked");
        assert!(
            err.is_redirect(),
            "{path}: expected redirect error, got {err}"
        );
    }

    let scheme_response = client
        .get(format!("{}/redirect-scheme", mock.base))
        .expect("initial mock URL allowed")
        .send()
        .await;
    if let Ok(response) = scheme_response {
        assert_eq!(response.status(), StatusCode::FOUND);
    }

    assert_eq!(
        mock.secret_hits(),
        0,
        "redirect target /secret must never be reached"
    );
}

/// The binary, sent through `proxy` by its environment as an operator's shell
/// would, with the address it listens on.
struct Proxied {
    child: Child,
    base: String,
}

impl Proxied {
    fn start(scratch: &Scratch, proxy: &str, block: &str) -> Self {
        let mut command = Command::new(env!("CARGO_BIN_EXE_taverne"));
        for ambient in [
            "http_proxy",
            "all_proxy",
            "ALL_PROXY",
            "no_proxy",
            "NO_PROXY",
        ] {
            command.env_remove(ambient);
        }
        let mut child = command
            .env("RUST_LOG", "info")
            .env("HTTP_PROXY", proxy)
            .env(http::BLOCK_PRIVATE_NET, block)
            .env("TAVERNE_DATA", &scratch.root)
            .env("TAVERNE_ADDR", "127.0.0.1:0")
            .stderr(Stdio::piped())
            .spawn()
            .expect("the binary runs");
        let logs = BufReader::new(child.stderr.as_mut().expect("the logs"));
        let addr = logs
            .lines()
            .map_while(Result::ok)
            .find_map(|line| Some(line.split_once(" addr=")?.1.split(' ').next()?.to_owned()))
            .expect("the server listens");
        Self {
            child,
            base: format!("http://{addr}"),
        }
    }
}

impl Drop for Proxied {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[tokio::test]
async fn public_only_never_hands_a_request_to_an_ambient_proxy() {
    let hits = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&hits);
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let proxy = format!("http://{}", listener.local_addr().expect("addr"));
    let inside = Router::new().fallback(move || async move {
        counted.fetch_add(1, Ordering::SeqCst);
        "TOP_SECRET"
    });
    tokio::spawn(async move { axum::serve(listener, inside).await });

    for (block, status, reached) in [
        ("false", StatusCode::OK, 1),
        ("true", StatusCode::BAD_GATEWAY, 0),
    ] {
        hits.store(0, Ordering::SeqCst);
        let scratch = Scratch::new("proxy");
        configure_speech(
            scratch.app(Policy::AllowPrivate),
            "http://metadata.invalid/v1/audio/speech",
        )
        .await;
        let server = Proxied::start(&scratch, &proxy, block);

        let answer = http::Client::with_policy(Policy::AllowPrivate)
            .post(format!("{}/api/speech", server.base))
            .expect("a local address")
            .json(&json!({ "text": "hello" }))
            .send()
            .await
            .expect("an answer");

        assert_eq!(answer.status(), status, "blocking: {block}");
        assert_eq!(hits.load(Ordering::SeqCst), reached, "blocking: {block}");
    }
}
