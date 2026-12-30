use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, ChildStderr, Command, Stdio};

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use axum::routing::{get, post};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use taverne::api::app::{document, router, wrap};
use taverne::api::error::{Code, Error, Json};
use taverne::api::guard::Hosts;
use taverne::api::state::Shared;
use taverne::store::data_dir::DataDir;
use tower::ServiceExt;

/// Sends `request` to `app` in process, with no socket in between, and reads
/// the whole answer.
async fn ask(app: Router, request: Request<Body>) -> (StatusCode, Value) {
    let answer = app.oneshot(request).await.unwrap();
    let status = answer.status();
    let body = answer.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&body).unwrap())
}

/// The whole app. The routes these tests reach read no file, so the data
/// folder is the temp folder, which is there and which nothing writes to.
fn app() -> Router {
    let data = DataDir::open(&std::env::temp_dir()).expect("the data folder opens");
    router(
        Shared::new(data, "http://127.0.0.1:1/api/v1"),
        Hosts::default(),
    )
}

fn asking(path: &str) -> Request<Body> {
    Request::builder().uri(path).body(Body::empty()).unwrap()
}

#[tokio::test]
async fn the_health_route_answers_while_the_server_is_up() {
    let (status, body) = ask(app(), asking("/api/health")).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({"status": "ok"}));
}

#[tokio::test]
async fn a_route_that_is_not_there_answers_not_found_in_the_one_shape() {
    let (status, body) = ask(app(), asking("/api/nothing-is-here")).await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "not_found");
    assert!(body["error"]["message"].is_string());
}

async fn takes_a_body(Json(_body): Json<Value>) -> StatusCode {
    StatusCode::NO_CONTENT
}

#[tokio::test]
async fn a_body_the_server_cannot_read_answers_bad_request_in_the_one_shape() {
    let app = wrap(Router::new().route("/api/takes-a-body", post(takes_a_body)));
    let request = Request::builder()
        .method("POST")
        .uri("/api/takes-a-body")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from("{this is not json"))
        .unwrap();

    let (status, body) = ask(app, request).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "bad_request");
    assert!(body["error"]["message"].is_string());
}

async fn fails() -> Error {
    Error::new(Code::Internal, "the test asked it to")
}

#[tokio::test]
async fn a_route_that_fails_at_the_servers_own_job_answers_internal_in_the_one_shape() {
    let app = wrap(Router::new().route("/api/fails", get(fails)));

    let (status, body) = ask(app, asking("/api/fails")).await;

    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(body["error"]["code"], "internal");
    assert_eq!(body["error"]["message"], "the test asked it to");
}

async fn panics() -> StatusCode {
    panic!("the secret the answer must not carry")
}

#[tokio::test]
async fn a_route_that_panics_answers_internal_without_the_panics_words() {
    let app = wrap(Router::new().route("/api/panics", get(panics)));

    let (status, body) = ask(app, asking("/api/panics")).await;

    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(body["error"]["code"], "internal");
    assert!(!body.to_string().contains("secret"));
}

#[tokio::test]
async fn the_server_serves_the_document_it_was_generated_from() {
    let answer = app().oneshot(asking("/api/openapi.json")).await.unwrap();

    assert_eq!(answer.status(), StatusCode::OK);
    assert_eq!(
        answer.headers()[header::CONTENT_TYPE]
            .to_str()
            .expect("a printable content type"),
        "application/json"
    );
    let body = answer.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(std::str::from_utf8(&body).unwrap(), document());
}

#[test]
fn the_checked_in_document_is_the_one_the_code_generates() {
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/openapi.json");
    let found = std::fs::read_to_string(file).unwrap();

    assert!(
        found == document(),
        "openapi.json is not what the code generates. Run `mise run openapi`."
    );
}

/// The frontend's client is generated from the document, one function per
/// operation id, and its schemas from the components the refs name.
#[test]
fn every_operation_has_its_own_id_and_every_ref_resolves() {
    let doc: Value = serde_json::from_str(document()).unwrap();
    let mut ids: Vec<&str> = doc["paths"]
        .as_object()
        .unwrap()
        .values()
        .flat_map(|path| path.as_object().unwrap().values())
        .map(|operation| operation["operationId"].as_str().expect("an operation id"))
        .collect();
    let all = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), all, "operation ids repeat: {ids:?}");

    let mut refs = Vec::new();
    collect_refs(&doc, &mut refs);
    for name in refs {
        let name = name.strip_prefix("#/components/schemas/").unwrap_or(&name);
        assert!(
            doc["components"]["schemas"].get(name).is_some(),
            "{name} is referenced but not in components"
        );
    }
}

fn collect_refs(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::Object(fields) => {
            if let Some(Value::String(target)) = fields.get("$ref") {
                found.push(target.clone());
            }
            fields.values().for_each(|field| collect_refs(field, found));
        }
        Value::Array(items) => items.iter().for_each(|item| collect_refs(item, found)),
        _ => {}
    }
}

#[test]
fn the_binary_names_the_address_it_cannot_read_and_fails() {
    let run = Command::new(env!("CARGO_BIN_EXE_taverne"))
        .env("TAVERNE_ADDR", "8000")
        .output()
        .expect("the binary runs");

    let said = String::from_utf8_lossy(&run.stderr);
    assert!(!run.status.success(), "{run:?}");
    assert!(said.contains("TAVERNE_ADDR"), "{said}");
    assert!(said.contains("127.0.0.1:8000"), "{said}");
}

/// The binary, started in a folder of its own, with the line it logged as it
/// came up. Its logs stay open, so writing more of them cannot break its pipe.
#[cfg(unix)]
struct Server {
    child: Child,
    logs: BufReader<ChildStderr>,
    listening: String,
    root: PathBuf,
}

#[cfg(unix)]
impl Server {
    /// Starts the binary in a scratch folder that holds a `data` folder,
    /// without `TAVERNE_DATA`, on a port the system picks.
    fn started() -> Self {
        let root = std::env::temp_dir().join(format!("taverne-api-{}", std::process::id()));
        drop(fs::remove_dir_all(&root));
        fs::create_dir_all(root.join("data")).expect("a scratch data folder");
        let mut child = Command::new(env!("CARGO_BIN_EXE_taverne"))
            .current_dir(&root)
            .env_remove("TAVERNE_DATA")
            .env("TAVERNE_ADDR", "127.0.0.1:0")
            .env("TAVERNE_HOSTS", " Taverne.test , ")
            .stderr(Stdio::piped())
            .spawn()
            .expect("the binary runs");
        let mut logs = BufReader::new(child.stderr.take().expect("the logs"));
        let listening = loop {
            let mut line = String::new();
            let read = logs.read_line(&mut line).expect("a line of the logs");
            assert!(read > 0, "the server stopped before it listened");
            if line.contains("is listening") {
                break line;
            }
        };
        Self {
            child,
            logs,
            listening,
            root,
        }
    }

    /// What the server logged as `name=` on the line it came up with.
    fn said(&self, name: &str) -> &str {
        let after = self
            .listening
            .split_once(&format!("{name}="))
            .expect("the field")
            .1;
        after.split_whitespace().next().expect("a value")
    }

    /// `GET path` over a socket, answer and all, as a client sees it.
    fn asked(&self, path: &str) -> String {
        self.asked_as(self.said("addr"), path)
    }

    /// `GET path` over a socket, sent for the host name `host`.
    fn asked_as(&self, host: &str, path: &str) -> String {
        let addr = self.said("addr");
        let mut socket = TcpStream::connect(addr).expect("the server takes the connection");
        write!(
            socket,
            "GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
        )
        .expect("the request goes out");
        let mut answer = String::new();
        socket
            .read_to_string(&mut answer)
            .expect("the answer comes back");
        answer
    }

    /// SIGTERM, then what the server left behind as it went.
    fn stopped(mut self) -> (bool, String) {
        let killed = Command::new("kill")
            .args(["-TERM", &self.child.id().to_string()])
            .status()
            .expect("kill runs");
        assert!(killed.success(), "the signal went nowhere");
        let ended = self.child.wait().expect("the server ends");
        let mut rest = String::new();
        drop(self.logs.read_to_string(&mut rest));
        drop(fs::remove_dir_all(&self.root));
        (ended.success(), rest)
    }
}

#[cfg(unix)]
#[test]
fn the_server_answers_on_its_socket_and_stops_on_a_signal() {
    let server = Server::started();

    assert!(
        server.said("data").ends_with("data/default-user"),
        "the server read {:?} without TAVERNE_DATA set",
        server.said("data")
    );
    let answer = server.asked("/api/health");
    assert!(answer.starts_with("HTTP/1.1 200 OK"), "{answer}");
    assert!(answer.ends_with("{\"status\":\"ok\"}"), "{answer}");
    let named = server.asked_as("taverne.test:443", "/api/health");
    assert!(named.starts_with("HTTP/1.1 200 OK"), "{named}");
    let rebound = server.asked_as("evil.test:8000", "/api/health");
    assert!(rebound.starts_with("HTTP/1.1 403"), "{rebound}");

    let (ended_well, rest) = server.stopped();

    assert!(ended_well, "a signal left the server with a failing exit");
    assert!(rest.contains("taverne stopped"), "{rest}");
    assert!(rest.contains("host=evil.test:8000"), "{rest}");
}

#[test]
fn the_document_describes_the_health_route_and_the_one_error_shape() {
    let api: Value = serde_json::from_str(document()).unwrap();

    assert!(api["paths"]["/api/health"]["get"].is_object());
    assert_eq!(
        api["components"]["schemas"]["Failure"]["properties"]["error"]["$ref"],
        "#/components/schemas/Error"
    );
    assert_eq!(
        api["components"]["schemas"]["Code"]["enum"],
        json!([
            "bad_request",
            "not_found",
            "forbidden",
            "conflict",
            "payload_too_large",
            "quota_exceeded",
            "too_many_requests",
            "internal",
            "upstream"
        ])
    );
}

async fn writes() -> StatusCode {
    StatusCode::NO_CONTENT
}

/// A wrapped route that takes any write, so only the guard can turn one down.
fn writable() -> Router {
    wrap(Router::new().route("/api/write", post(writes).delete(writes).get(writes)))
}

fn writing(method: &str, headers: &[(&str, &str)]) -> Request<Body> {
    let mut request = Request::builder().method(method).uri("/api/write");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    request.body(Body::empty()).unwrap()
}

async fn status_of(request: Request<Body>) -> StatusCode {
    writable().oneshot(request).await.unwrap().status()
}

#[tokio::test]
async fn a_write_from_another_site_answers_forbidden_in_the_one_shape() {
    let request = writing("POST", &[("sec-fetch-site", "cross-site")]);

    let (status, body) = ask(writable(), request).await;

    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["code"], "forbidden");
}

#[tokio::test]
async fn sec_fetch_site_lets_through_only_the_same_origin_or_the_user() {
    for (site, expected) in [
        ("same-origin", StatusCode::NO_CONTENT),
        ("none", StatusCode::NO_CONTENT),
        ("same-site", StatusCode::FORBIDDEN),
        ("cross-site", StatusCode::FORBIDDEN),
    ] {
        let headers = [("sec-fetch-site", site), ("origin", "http://evil.test")];
        assert_eq!(
            status_of(writing("POST", &headers)).await,
            expected,
            "{site}"
        );
        assert_eq!(
            status_of(writing("DELETE", &headers)).await,
            expected,
            "{site}"
        );
    }
}

#[tokio::test]
async fn without_sec_fetch_site_the_origin_must_name_the_host() {
    let host = [("host", "taverne.test:8000")];
    let cases = [
        ("http://taverne.test:8000", StatusCode::NO_CONTENT),
        ("https://Taverne.test:8000", StatusCode::NO_CONTENT),
        ("http://taverne.test", StatusCode::FORBIDDEN),
        ("http://evil.test", StatusCode::FORBIDDEN),
        ("null", StatusCode::FORBIDDEN),
    ];
    for (origin, expected) in cases {
        let headers = [host[0], ("origin", origin)];
        assert_eq!(
            status_of(writing("POST", &headers)).await,
            expected,
            "{origin}"
        );
    }
    let bare = writing("POST", &[("origin", "http://taverne.test")]);
    assert_eq!(status_of(bare).await, StatusCode::FORBIDDEN, "no host");
}

#[tokio::test]
async fn reads_and_requests_from_no_browser_pass() {
    let cross = [("sec-fetch-site", "cross-site")];
    assert_eq!(
        status_of(writing("GET", &cross)).await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        status_of(writing("POST", &[])).await,
        StatusCode::NO_CONTENT
    );
}

#[tokio::test]
async fn a_write_whose_body_a_page_may_send_unasked_answers_bad_request() {
    for kind in [
        "text/plain",
        "text/plain;charset=UTF-8",
        "application/x-www-form-urlencoded",
        "Multipart/Form-Data; boundary=x",
    ] {
        let headers = [("content-type", kind), ("sec-fetch-site", "same-origin")];
        let (status, body) = ask(writable(), writing("POST", &headers)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{kind}");
        assert_eq!(body["error"]["code"], "bad_request");
    }
    let untyped = Request::builder()
        .method("POST")
        .uri("/api/write")
        .header("content-length", "6")
        .body(Body::from("filler"))
        .unwrap();
    assert_eq!(status_of(untyped).await, StatusCode::BAD_REQUEST, "no type");
    let raw = [("content-type", "application/octet-stream")];
    assert_eq!(
        status_of(writing("POST", &raw)).await,
        StatusCode::NO_CONTENT
    );
}

#[tokio::test]
async fn only_the_loopback_names_and_the_given_ones_are_answered() {
    let data = DataDir::open(&std::env::temp_dir()).expect("the data folder opens");
    let shared = Shared::new(data, "http://127.0.0.1:1/api/v1");
    let app = router(shared, Hosts::new(["Taverne.example:443", "::2"]));
    for (host, expected) in [
        ("localhost:8000", StatusCode::OK),
        ("127.0.0.1", StatusCode::OK),
        ("[::1]:8000", StatusCode::OK),
        ("taverne.EXAMPLE.:443", StatusCode::OK),
        ("evil.test", StatusCode::FORBIDDEN),
        ("127.0.0.1.evil.test", StatusCode::FORBIDDEN),
        ("[::2]:8000", StatusCode::OK),
        ("[::3]:8000", StatusCode::FORBIDDEN),
    ] {
        let request = Request::builder()
            .uri("/api/health")
            .header("host", host)
            .body(Body::empty())
            .unwrap();
        let (status, body) = ask(app.clone(), request).await;
        assert_eq!(status, expected, "{host}");
        if expected == StatusCode::FORBIDDEN {
            assert_eq!(body["error"]["code"], "forbidden", "{host}");
        }
    }
    let (status, _) = ask(app, asking("/api/health")).await;
    assert_eq!(status, StatusCode::OK, "no Host");
}

#[tokio::test]
async fn healthcheck_probe_accepts_live_server_and_rejects_failures() {
    use std::net::{Ipv4Addr, SocketAddr};
    use taverne::api::serve::{HealthcheckError, probe_health};
    use tokio::io::AsyncWriteExt;
    use tokio::net::TcpListener;

    let data = DataDir::open(&std::env::temp_dir()).expect("the data folder opens");
    let shared = Shared::new(data, "http://127.0.0.1:1/api/v1");
    let app = router(shared, Hosts::new(["taverne.example"]));
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, app).await });

    let probe_addr = SocketAddr::from((Ipv4Addr::UNSPECIFIED, addr.port()));
    let result = tokio::task::spawn_blocking(move || probe_health(probe_addr))
        .await
        .unwrap();
    assert!(result.is_ok(), "{result:?}");
    server.abort();

    let bad_listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let bad_addr = bad_listener.local_addr().unwrap();
    let bad_server = tokio::spawn(async move {
        if let Ok((mut stream, _)) = bad_listener.accept().await {
            let _ = stream
                .write_all(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\n\r\n")
                .await;
        }
    });
    let status_err = tokio::task::spawn_blocking(move || probe_health(bad_addr))
        .await
        .unwrap()
        .unwrap_err();
    assert!(
        matches!(status_err, HealthcheckError::Status(_)),
        "{status_err:?}"
    );
    bad_server.abort();

    let closed = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let closed_addr = closed.local_addr().unwrap();
    drop(closed);
    let io_err = tokio::task::spawn_blocking(move || probe_health(closed_addr))
        .await
        .unwrap()
        .unwrap_err();
    assert!(matches!(io_err, HealthcheckError::Io(_)), "{io_err:?}");
}
