mod http;
mod scripts;
mod storage;

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::Value;
use taverne::store::data_dir::DataDir;
use tower::ServiceExt;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

pub(crate) struct Scratch {
    pub(crate) root: PathBuf,
}

impl Scratch {
    pub(crate) fn new(label: &str) -> Self {
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "taverne-quotas-{label}-{}-{seq}",
            std::process::id()
        ));
        drop(fs::remove_dir_all(&root));
        fs::create_dir_all(&root).expect("scratch dir");
        Self { root }
    }

    pub(crate) fn data(&self) -> DataDir {
        DataDir::open(&self.root).expect("open data dir")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.root));
    }
}

pub(crate) async fn send_json(app: Router, request: Request<Body>) -> (StatusCode, Value) {
    let response = app.oneshot(request).await.expect("route answers");
    let status = response.status();
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes();
    let body = serde_json::from_slice(&bytes).unwrap_or_else(|_| {
        panic!(
            "expected JSON error body, got status {status}: {:?}",
            String::from_utf8_lossy(&bytes)
        )
    });
    (status, body)
}

#[test]
fn binary_rejects_invalid_quota_env_vars() {
    let scratch = Scratch::new("bad-env");
    for var in [
        "TAVERNE_MAX_DISK_BYTES",
        "TAVERNE_MAX_UPLOAD_BYTES",
        "TAVERNE_MAX_CONCURRENT_REPLIES",
        "TAVERNE_MAX_VECTORS",
        "TAVERNE_MAX_SCRIPT_STEPS",
        "TAVERNE_SCRIPT_TIMEOUT_MS",
    ] {
        for bad in ["0", "-5", "nope"] {
            let output = Command::new(env!("CARGO_BIN_EXE_taverne"))
                .env("TAVERNE_DATA", &scratch.root)
                .env(var, bad)
                .output()
                .expect("binary runs");
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(!output.status.success(), "{var}={bad}: {stderr}");
            assert!(stderr.contains(var), "{var}={bad}: {stderr}");
        }
    }
}
