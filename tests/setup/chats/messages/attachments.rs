use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use taverne::format::chat::Chat;
use taverne::store::data_dir::Kind;
use taverne::store::data_dir::attachments::LARGEST_FILE;
use tower::ServiceExt;

use super::{BEA, bea, route, said, start};
use crate::{Fixture, ask};

/// A PNG of one transparent pixel.
pub fn pixel() -> Vec<u8> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::RgbaImage::new(1, 1)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    bytes.into_inner()
}

/// Sends `body` as it is, and answers the status, the content type and the
/// body.
pub async fn send(
    fixture: &Fixture,
    method: &str,
    path: &str,
    body: &[u8],
) -> (StatusCode, Option<String>, Vec<u8>) {
    let answer = fixture
        .app()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header(header::CONTENT_TYPE, "application/octet-stream")
                .body(Body::from(body.to_vec()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = answer.status();
    let kind = answer
        .headers()
        .get(header::CONTENT_TYPE)
        .map(|value| value.to_str().unwrap().to_owned());
    let bytes = answer.into_body().collect().await.unwrap().to_bytes();
    (status, kind, bytes.to_vec())
}

/// Uploads `body` to `path` and answers the entry it was kept as.
pub async fn upload(fixture: &Fixture, path: &str, body: &[u8]) -> Value {
    let (status, _, answer) = send(fixture, "POST", path, body).await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&answer)
    );
    serde_json::from_slice(&answer).unwrap()
}

fn api(url: &Value) -> String {
    format!("/api{}", url.as_str().unwrap())
}

#[tokio::test]
async fn uploads_reads_and_deletes_an_image() {
    let fixture = Fixture::new("attach-image");

    let entry = upload(&fixture, "/api/user/images/Bea", &pixel()).await;

    assert_eq!(entry["type"], "image");
    let url = entry["url"].as_str().unwrap();
    assert!(
        url.starts_with("/user/images/Bea/") && url.ends_with(".png"),
        "{url}"
    );
    let kept = fixture.data().path(Kind::UserImages).join("Bea");
    assert_eq!(std::fs::read_dir(&kept).unwrap().count(), 1);
    let (status, kind, bytes) = send(&fixture, "GET", &api(&entry["url"]), b"").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(kind.as_deref(), Some("image/png"));
    assert_eq!(bytes, pixel());

    let (status, _) = ask(fixture.app(), "DELETE", &api(&entry["url"]), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _, _) = send(&fixture, "GET", &api(&entry["url"]), b"").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn uploads_reads_and_deletes_a_text_file_under_a_safe_name() {
    let fixture = Fixture::new("attach-file");

    let entry = upload(
        &fixture,
        "/api/user/files?name=My%20notes%20(v2).md",
        b"# Notes\nBea likes tea.",
    )
    .await;

    assert_eq!(entry["name"], "My notes (v2).md");
    assert_eq!(entry["size"], 22);
    assert!(entry["created"].as_i64().unwrap() > 0);
    let url = entry["url"].as_str().unwrap();
    assert!(
        url.starts_with("/user/files/") && url.ends_with("_My_notes__v2_.md"),
        "{url}"
    );
    let (status, kind, bytes) = send(&fixture, "GET", &api(&entry["url"]), b"").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(kind.as_deref(), Some("text/plain; charset=utf-8"));
    assert_eq!(bytes, b"# Notes\nBea likes tea.");

    let (status, _) = ask(fixture.app(), "DELETE", &api(&entry["url"]), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = ask(fixture.app(), "DELETE", &api(&entry["url"]), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn an_upload_from_another_site_or_as_plain_text_keeps_nothing() {
    let fixture = Fixture::new("attach-cross-site");

    let cross = Request::builder()
        .method("POST")
        .uri("/api/user/files?name=fill.txt")
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .header("sec-fetch-site", "cross-site")
        .body(Body::from("filler"))
        .unwrap();
    let answer = fixture.app().oneshot(cross).await.unwrap();
    assert_eq!(answer.status(), StatusCode::FORBIDDEN);
    let plain = Request::builder()
        .method("POST")
        .uri("/api/user/files?name=fill.txt")
        .header(header::CONTENT_TYPE, "text/plain")
        .body(Body::from("filler"))
        .unwrap();
    let answer = fixture.app().oneshot(plain).await.unwrap();
    assert_eq!(answer.status(), StatusCode::BAD_REQUEST);

    assert!(!fixture.data().path(Kind::User).exists());
}

#[tokio::test]
async fn uploads_past_the_limits_or_of_the_wrong_kind_are_turned_down() {
    let fixture = Fixture::new("attach-limits");

    let large = vec![b'a'; LARGEST_FILE + 1];
    let (status, _, _) = send(&fixture, "POST", "/api/user/files?name=big.txt", &large).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _, _) = send(
        &fixture,
        "POST",
        "/api/user/files?name=x.bin",
        b"\xff\xfe\0",
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "no UTF-8 text");
    let (status, _, _) = send(&fixture, "POST", "/api/user/images/Bea", b"<svg/>").await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "no picture taverne keeps");
    assert!(
        !fixture.data().path(Kind::User).exists(),
        "nothing was kept"
    );
}

#[tokio::test]
async fn names_that_would_leave_their_folder_name_nothing() {
    let fixture = Fixture::new("attach-names");
    std::fs::write(fixture.data().user().join("secret.txt"), "hidden").unwrap();

    for path in [
        "/api/user/images/%2E%2E/secret.txt",
        "/api/user/images/..%2F..%2F/secret.txt",
        "/api/user/files/..%2F..%2Fsecret.txt",
        "/api/user/files/%252E%252E%252F%252E%252E%252Fsecret.txt",
        "/api/user/files/.hidden",
    ] {
        let (status, _, body) = send(&fixture, "GET", path, b"").await;
        assert_eq!(
            status,
            StatusCode::BAD_REQUEST,
            "{path}: {}",
            String::from_utf8_lossy(&body)
        );
        let (status, _, _) = send(&fixture, "DELETE", path, b"").await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{path}");
    }
    let (status, _, _) = send(&fixture, "POST", "/api/user/images/%2E%2E", &pixel()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        fixture.text(&fixture.data().user().join("secret.txt")),
        "hidden"
    );
}

#[tokio::test]
async fn a_message_carries_its_attachments_under_sillytaverns_keys() {
    let fixture = Fixture::new("attach-message");
    bea(&fixture);
    let (chat, revision) = start(&fixture, BEA, json!({})).await;
    let image = upload(&fixture, "/api/user/images/Bea", &pixel()).await;
    let file = upload(&fixture, "/api/user/files?name=notes.txt", b"Tea.").await;
    let mut sent = said(&revision, "Look.");
    sent["attachments"] = json!({"media": [image], "files": [file]});

    let (status, added) = ask(
        fixture.app(),
        "POST",
        &route(BEA, &chat, "/messages"),
        Some(sent),
    )
    .await;

    assert_eq!(status, StatusCode::CREATED, "{added}");
    let path = fixture
        .data()
        .file(Kind::Chats, &[BEA, &format!("{chat}.jsonl")])
        .unwrap();
    let held = Chat::parse(&fixture.text(&path));
    let extra = held.message(1).unwrap().extra().unwrap().clone();
    assert_eq!(
        Value::Object(extra),
        json!({
            "media": [{"url": image["url"], "type": "image"}],
            "inline_image": true,
            "files": [{"url": file["url"], "size": 4, "name": "notes.txt", "created": file["created"]}],
        })
    );
}

#[tokio::test]
async fn a_message_cannot_carry_what_was_never_uploaded() {
    let fixture = Fixture::new("attach-unknown");
    bea(&fixture);
    let (chat, revision) = start(&fixture, BEA, json!({})).await;
    let mut sent = said(&revision, "Look.");
    sent["attachments"] = json!({"media": [{"url": "/user/images/Bea/none.png", "type": "image"}]});

    let (status, _) = ask(
        fixture.app(),
        "POST",
        &route(BEA, &chat, "/messages"),
        Some(sent),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn an_attachment_the_browser_holds_answers_not_modified() {
    let fixture = Fixture::new("attach-etag");
    let entry = upload(&fixture, "/api/user/images/Bea", &pixel()).await;
    let asked = |tag: Option<String>| {
        let mut request = Request::builder().uri(api(&entry["url"]));
        if let Some(tag) = tag {
            request = request.header(header::IF_NONE_MATCH, tag);
        }
        fixture.app().oneshot(request.body(Body::empty()).unwrap())
    };

    let first = asked(None).await.unwrap();
    assert_eq!(first.status(), StatusCode::OK);
    assert_eq!(first.headers()[header::CACHE_CONTROL], "private, no-cache");
    assert_eq!(first.headers()[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    let tag = first.headers()[header::ETAG].to_str().unwrap().to_owned();
    let again = asked(Some(tag)).await.unwrap();

    assert_eq!(again.status(), StatusCode::NOT_MODIFIED);
    assert!(
        again
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .is_empty()
    );
}
