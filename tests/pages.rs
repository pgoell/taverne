use std::fs;
use std::path::PathBuf;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use taverne::api::app::pages::Pages;
use taverne::api::app::{site, wrap};
use taverne::api::guard::Hosts;
use taverne::api::state::Shared;
use taverne::store::data_dir::DataDir;
use tower::ServiceExt;

const INDEX: &str = "<!doctype html><div id=\"app\"></div>";

fn scratch(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("taverne-pages-{name}-{}", std::process::id()));
    drop(fs::remove_dir_all(&folder));
    fs::create_dir_all(folder.join("assets")).expect("a scratch folder");
    folder
}

fn app(name: &str) -> Router {
    let folder = scratch(name);
    fs::write(folder.join("index.html"), INDEX).expect("the index");
    fs::write(folder.join("assets/app.js"), "export {};").expect("an asset");
    let data = DataDir::open(&std::env::temp_dir()).expect("the data folder opens");
    site(
        Shared::new(data, "http://127.0.0.1:1/api/v1"),
        Hosts::default(),
        Pages::open(&folder).expect("the pages open"),
    )
}

async fn get(app: Router, path: &str) -> (StatusCode, String, String, String) {
    let request = Request::builder().uri(path).body(Body::empty()).unwrap();
    let answer = app.oneshot(request).await.unwrap();
    let status = answer.status();
    let header = |name| {
        answer
            .headers()
            .get(name)
            .map(|value| value.to_str().unwrap().to_owned())
            .unwrap_or_default()
    };
    let (kind, cache) = (header(header::CONTENT_TYPE), header(header::CACHE_CONTROL));
    let body = answer.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        kind,
        cache,
        String::from_utf8(body.to_vec()).unwrap(),
    )
}

#[tokio::test]
async fn the_root_and_a_page_of_the_app_answer_the_index() {
    let app = app("index");
    for path in ["/", "/chat/Ada%20Lovelace?chat=first", "/settings"] {
        let (status, kind, cache, body) = get(app.clone(), path).await;

        assert_eq!(status, StatusCode::OK, "{path}");
        assert_eq!(kind, "text/html", "{path}");
        assert_eq!(cache, "no-cache", "{path}");
        assert_eq!(body, INDEX, "{path}");
    }
}

#[tokio::test]
async fn a_file_of_the_build_answers_itself_and_is_kept_for_a_year() {
    let (status, kind, cache, body) = get(app("file"), "/assets/app.js").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(kind, "text/javascript");
    assert_eq!(cache, "public, max-age=31536000, immutable");
    assert_eq!(body, "export {};");
}

#[tokio::test]
async fn a_missing_asset_answers_the_index_and_is_asked_for_again() {
    let (status, kind, cache, body) = get(app("missing"), "/assets/gone-1234.js").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(kind, "text/html");
    assert_eq!(cache, "no-cache");
    assert_eq!(body, INDEX);
}

#[tokio::test]
async fn the_api_still_answers_and_its_unknown_paths_stay_not_found() {
    let app = app("api");
    let (status, _, _, body) = get(app.clone(), "/api/health").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, "{\"status\":\"ok\"}");

    for path in ["/api", "/api/", "/api/nothing-is-here"] {
        let (status, kind, _, body) = get(app.clone(), path).await;

        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
        assert_eq!(kind, "application/json", "{path}");
        assert!(body.contains("\"not_found\""), "{path}: {body}");
    }
}

#[tokio::test]
async fn a_path_cannot_leave_the_folder() {
    let (_, _, _, body) = get(app("escape"), "/../../../../etc/hostname").await;

    assert_eq!(body, INDEX);
}

#[test]
fn a_folder_without_an_index_is_refused_and_named() {
    let folder = scratch("empty");

    let refused = Pages::open(&folder).expect_err("no index, no pages");

    assert!(refused.to_string().contains(folder.to_str().unwrap()));
}

#[tokio::test]
async fn an_unchanged_asset_answers_not_modified_and_is_kept_for_a_year() {
    let app = app("revalidate");
    let first = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/assets/app.js")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let changed = first.headers()[header::LAST_MODIFIED].clone();

    let again = app
        .oneshot(
            Request::builder()
                .uri("/assets/app.js")
                .header(header::IF_MODIFIED_SINCE, changed)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(again.status(), StatusCode::NOT_MODIFIED);
    assert_eq!(
        again.headers()[header::CACHE_CONTROL],
        "public, max-age=31536000, immutable"
    );
}

#[tokio::test]
async fn a_missing_asset_the_browser_holds_is_still_asked_for_again() {
    let app = app("missing-held");
    let first = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/assets/gone-1234.js")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let changed = first.headers()[header::LAST_MODIFIED].clone();

    let again = app
        .oneshot(
            Request::builder()
                .uri("/assets/gone-1234.js")
                .header(header::IF_MODIFIED_SINCE, changed)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(again.headers()[header::CACHE_CONTROL], "no-cache");
}

#[tokio::test]
async fn json_and_asset_answers_compress_when_the_client_accepts_it() {
    let app = app("compress");
    let answer = app
        .oneshot(
            Request::builder()
                .uri("/api/openapi.json")
                .header(header::ACCEPT_ENCODING, "gzip, br")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(answer.status(), StatusCode::OK);
    let encoding = answer
        .headers()
        .get(header::CONTENT_ENCODING)
        .and_then(|value| value.to_str().ok());
    assert!(matches!(encoding, Some("br" | "gzip")), "{encoding:?}");
}

#[tokio::test]
async fn archive_and_audio_answers_stay_uncompressed() {
    for kind in ["application/zip", "audio/mpeg", "video/mp4"] {
        let routes = Router::new().route(
            "/file",
            axum::routing::get(move || async move {
                ([(header::CONTENT_TYPE, kind)], "a".repeat(4096))
            }),
        );
        let answer = wrap(routes)
            .oneshot(
                Request::builder()
                    .uri("/file")
                    .header(header::ACCEPT_ENCODING, "br, gzip")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(answer.status(), StatusCode::OK);
        assert_eq!(
            answer.headers().get(header::CONTENT_ENCODING),
            None,
            "{kind}"
        );
    }
}
