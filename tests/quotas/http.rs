use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use axum::routing::{get, post};
use http_body_util::BodyExt;
use serde_json::json;
use taverne::api::app::router;
use taverne::api::guard::Hosts;
use taverne::api::state::Shared;
use taverne::format::card::{self, Card};
use taverne::store::characters::sites::{SiteError, Sites};
use taverne::store::data_dir::{DataDir, Kind};
use tokio::net::TcpListener;
use tokio::sync::Notify;
use tower::ServiceExt;

use crate::{Scratch, send_json};

#[tokio::test]
async fn upload_cap_rejects_oversized_route_uploads_and_allows_small_ones() {
    let scratch = Scratch::new("upload-cap");
    let shared = Shared::new(scratch.data(), "http://127.0.0.1:1/api/v1").with_max_upload_bytes(64);
    let app = router(shared, Hosts::default());

    let too_big = Request::builder()
        .method("POST")
        .uri("/api/user/files?name=over.txt")
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .body(Body::from(vec![b'a'; 65]))
        .unwrap();
    let (status, body) = send_json(app.clone(), too_big).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(body["error"]["code"], "payload_too_large");

    let import_too_big = Request::builder()
        .method("POST")
        .uri("/api/characters/import")
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .body(Body::from(vec![b'{'; 100]))
        .unwrap();
    let (status, body) = send_json(app.clone(), import_too_big).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(body["error"]["code"], "payload_too_large");

    let workspace_too_big = Request::builder()
        .method("POST")
        .uri("/api/workspace/import")
        .header(header::CONTENT_TYPE, "application/zip")
        .body(Body::from(vec![b'P'; 100]))
        .unwrap();
    let (status, body) = send_json(app.clone(), workspace_too_big).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(body["error"]["code"], "payload_too_large");

    let small = Request::builder()
        .method("POST")
        .uri("/api/user/files?name=ok.txt")
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .body(Body::from(vec![b'a'; 32]))
        .unwrap();
    let (status, _) = send_json(app, small).await;
    assert_eq!(status, StatusCode::CREATED);
}

#[tokio::test]
async fn upload_cap_rejects_oversized_card_url_downloads() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let server = Router::new().route(
        "/user/repo/main/big.json",
        get(|| async { ([("content-type", "application/json")], vec![b'a'; 256]) }),
    );
    tokio::spawn(async move { axum::serve(listener, server).await });

    let sites = Sites::served_by(&origin).unwrap().with_max_download(64);
    let err = sites
        .card("https://raw.githubusercontent.com/user/repo/main/big.json")
        .await
        .unwrap_err();
    assert!(matches!(err, SiteError::TooLarge { limit: 64 }), "{err:?}");

    let scratch = Scratch::new("upload-url");
    let shared = Shared::new(scratch.data(), "http://127.0.0.1:1/api/v1")
        .with_sites(Sites::served_by(&origin).unwrap())
        .with_max_upload_bytes(64);
    let app = router(shared, Hosts::default());

    let request = Request::builder()
        .method("POST")
        .uri("/api/characters/import-url")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({"url": "https://raw.githubusercontent.com/user/repo/main/big.json"}).to_string(),
        ))
        .unwrap();
    let (status, body) = send_json(app, request).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(body["error"]["code"], "payload_too_large");
}

fn minimal_png() -> Vec<u8> {
    let mut image = image::RgbImage::new(2, 2);
    for pixel in image.pixels_mut() {
        *pixel = image::Rgb([10, 20, 30]);
    }
    let mut bytes = Vec::new();
    image
        .write_to(&mut io::Cursor::new(&mut bytes), image::ImageFormat::Png)
        .unwrap();
    bytes
}

fn seed_card(data: &DataDir, name: &str) {
    let raw = json!({
        "spec": "chara_card_v2",
        "data": {
            "name": name,
            "first_mes": "Hello."
        }
    });
    let png = card::write(&minimal_png(), &Card::from_value(&raw)).unwrap();
    let path = data
        .file(Kind::Characters, &[&format!("{name}.png")])
        .unwrap();
    data.write(&path, &mut png.as_slice()).unwrap();
}

#[tokio::test]
async fn concurrent_reply_cap_blocks_overflow_and_releases_when_finished() {
    let gate = Arc::new(Notify::new());
    let released = Arc::new(AtomicBool::new(false));
    let started = Arc::new(Notify::new());
    let gate_srv = Arc::clone(&gate);
    let released_srv = Arc::clone(&released);
    let started_srv = Arc::clone(&started);

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/api/v1", listener.local_addr().unwrap());
    let mock = Router::new().route(
        "/api/v1/chat/completions",
        post(move || {
            let gate = Arc::clone(&gate_srv);
            let released = Arc::clone(&released_srv);
            let started = Arc::clone(&started_srv);
            async move {
                started.notify_one();
                while !released.load(Ordering::SeqCst) {
                    gate.notified().await;
                }
                let chunk = "data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
                ([("content-type", "text/event-stream")], chunk)
            }
        }),
    );
    tokio::spawn(async move { axum::serve(listener, mock).await });

    let scratch = Scratch::new("concurrent-replies");
    let data = scratch.data();
    taverne::store::presets::default::seed(&data).unwrap();
    seed_card(&data, "Alice");
    seed_card(&data, "Bob");

    let shared = Shared::new(data, base).with_max_concurrent_replies(1);
    let app = router(shared, Hosts::default());

    let put_key = Request::builder()
        .method("PUT")
        .uri("/api/keys/openrouter")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({"key": "sk-or-v1-test"}).to_string()))
        .unwrap();
    let (status, _) = send_json(app.clone(), put_key).await;
    assert_eq!(status, StatusCode::OK);

    let start_chat = |card: &str| {
        Request::builder()
            .method("POST")
            .uri(format!("/api/characters/{card}/chats"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({"name": "c1"}).to_string()))
            .unwrap()
    };
    let (status, alice_chat) = send_json(app.clone(), start_chat("Alice")).await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, bob_chat) = send_json(app.clone(), start_chat("Bob")).await;
    assert_eq!(status, StatusCode::CREATED);

    let alice_rev = alice_chat["revision"].as_str().unwrap().to_owned();
    let bob_rev = bob_chat["revision"].as_str().unwrap().to_owned();

    let reply_req = |card: &str, rev: &str| {
        Request::builder()
            .method("POST")
            .uri(format!("/api/characters/{card}/chats/c1/reply"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({
                    "revision": rev,
                    "text": "Ping",
                    "model": "openai/gpt-4o-mini"
                })
                .to_string(),
            ))
            .unwrap()
    };

    let first_response = app
        .clone()
        .oneshot(reply_req("Alice", &alice_rev))
        .await
        .unwrap();
    assert_eq!(first_response.status(), StatusCode::OK);
    tokio::time::timeout(Duration::from_secs(5), started.notified())
        .await
        .expect("first reply reached mock provider");

    let (same_chat_status, same_chat_body) =
        send_json(app.clone(), reply_req("Alice", &alice_rev)).await;
    assert_eq!(same_chat_status, StatusCode::CONFLICT);
    assert_eq!(same_chat_body["error"]["code"], "conflict");

    let (second_status, second_body) = send_json(app.clone(), reply_req("Bob", &bob_rev)).await;
    assert_eq!(second_status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(second_body["error"]["code"], "too_many_requests");

    let script_req = Request::builder()
        .method("POST")
        .uri("/api/characters/Bob/chats/c1/script")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({"script": "/pass hi"}).to_string()))
        .unwrap();
    let (script_status, script_body) = send_json(app.clone(), script_req).await;
    assert_eq!(script_status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(script_body["error"]["code"], "too_many_requests");

    released.store(true, Ordering::SeqCst);
    gate.notify_waiters();
    let _drained = first_response.into_body().collect().await.unwrap();

    let mut allowed = false;
    for _ in 0..50 {
        let resp = app
            .clone()
            .oneshot(reply_req("Bob", &bob_rev))
            .await
            .unwrap();
        if resp.status() == StatusCode::OK {
            let _drained = resp.into_body().collect().await.unwrap();
            allowed = true;
            break;
        }
        assert_eq!(resp.status(), StatusCode::TOO_MANY_REQUESTS);
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(allowed, "Bob's reply should succeed after Alice finishes");
}
