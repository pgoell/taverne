//! Regression tests for parser, import, concurrency, and round-trip hardening.

use std::fs;
use std::io::{Cursor, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use serde_json::Value;
use taverne::api::app::router;
use taverne::api::guard::Hosts;
use taverne::api::state::Shared;
use taverne::format::chat::Timestamp;
use taverne::store::data_dir::DataDir;
use tower::ServiceExt;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

pub const PIXEL: &[u8] = include_bytes!("../card/pixel.png");
pub const NOW: Timestamp = Timestamp::from_unix_millis(1_767_603_900_000);

pub struct Scratch {
    root: PathBuf,
    pub data: DataDir,
}

impl Scratch {
    pub fn new(label: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "taverne-hardening-{}-{label}-{id}",
            std::process::id()
        ));
        drop(fs::remove_dir_all(&root));
        fs::create_dir_all(&root).expect("scratch folder");
        let data = DataDir::open(&root).expect("data dir");
        Self { root, data }
    }

    pub fn app(&self) -> Router {
        router(
            Shared::new(self.data.clone(), "http://127.0.0.1:1/api/v1"),
            Hosts::default(),
        )
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.root));
    }
}

pub fn png_solid(width: u32, height: u32, rgb: [u8; 3]) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    image::RgbImage::from_pixel(width, height, image::Rgb(rgb))
        .write_to(&mut out, image::ImageFormat::Png)
        .expect("encode png");
    out.into_inner()
}

pub fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in files {
        writer
            .start_file(*name, SimpleFileOptions::default())
            .expect("zip entry");
        writer.write_all(bytes).expect("zip bytes");
    }
    writer.finish().expect("zip finish").into_inner()
}

pub fn chunk(kind: [u8; 4], data: &[u8]) -> Vec<u8> {
    let mut bytes = u32::try_from(data.len()).unwrap().to_be_bytes().to_vec();
    bytes.extend_from_slice(&kind);
    bytes.extend_from_slice(data);
    bytes.extend_from_slice(&crc32fast::hash(&bytes[4..]).to_be_bytes());
    bytes
}

pub fn signature_and_iend() -> Vec<u8> {
    [&b"\x89PNG\r\n\x1a\n"[..], &chunk(*b"IEND", b"")].concat()
}

pub async fn send_json(
    app: Router,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut req = Request::builder()
        .method(method)
        .uri(path)
        .header(header::HOST, "127.0.0.1:8000")
        .header(header::ORIGIN, "http://127.0.0.1:8000");
    let payload = match body {
        Some(value) => {
            req = req.header(header::CONTENT_TYPE, "application/json");
            Body::from(value.to_string())
        }
        None => Body::empty(),
    };
    let response = app.oneshot(req.body(payload).unwrap()).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let parsed = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    (status, parsed)
}

pub async fn send_bytes(
    app: Router,
    method: &str,
    path: &str,
    content_type: &str,
    body: Vec<u8>,
) -> StatusCode {
    let req = Request::builder()
        .method(method)
        .uri(path)
        .header(header::HOST, "127.0.0.1:8000")
        .header(header::ORIGIN, "http://127.0.0.1:8000")
        .header(header::CONTENT_TYPE, content_type)
        .body(Body::from(body))
        .unwrap();
    app.oneshot(req).await.unwrap().status()
}

mod format;
mod store;
