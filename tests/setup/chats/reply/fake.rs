use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// What the fake answers one request with.
#[derive(Clone)]
pub enum Answer {
    /// A streamed body, its pieces written `pause` apart.
    Stream {
        pieces: Vec<String>,
        pause: Duration,
    },
    /// A status and a whole body.
    Body(u16, String),
}

#[derive(Default)]
struct Log {
    bodies: Vec<Value>,
    gone: bool,
}

/// OpenRouter's stand-in: answers each request with the next of its answers
/// and keeps every request body.
pub struct Fake {
    pub base: String,
    log: Arc<Mutex<Log>>,
}

impl Fake {
    pub async fn start(answers: Vec<Answer>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let base = format!(
            "http://{}/api/v1",
            listener.local_addr().expect("an address")
        );
        let log = Arc::new(Mutex::new(Log::default()));
        let serving = Arc::clone(&log);
        let queue = Arc::new(Mutex::new(VecDeque::from(answers)));
        tokio::spawn(async move {
            while let Ok((socket, _)) = listener.accept().await {
                let next = queue.lock().expect("the queue").pop_front();
                let log = Arc::clone(&serving);
                tokio::spawn(async move { serve(socket, next, &log).await });
            }
        });
        Self { base, log }
    }

    /// The bodies of the requests so far, oldest first.
    pub fn bodies(&self) -> Vec<Value> {
        self.log.lock().expect("the log").bodies.clone()
    }

    /// Whether a client closed its connection before its answer was over.
    pub async fn client_left(&self) -> bool {
        for _ in 0..400 {
            if self.log.lock().expect("the log").gone {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        false
    }
}

/// A reply streamed as `texts`, each its own chunk, ending with the usage of
/// a prompt whose first `cached` tokens came from the cache.
pub fn reply(texts: &[&str], cached: u64) -> Vec<String> {
    let mut pieces: Vec<String> = texts
        .iter()
        .map(|text| data(&json!({"choices": [{"delta": {"content": text}}]})))
        .collect();
    pieces.push(data(&json!({
        "choices": [{"delta": {}, "finish_reason": "stop"}],
        "usage": {
            "prompt_tokens": 120,
            "completion_tokens": 9,
            "prompt_tokens_details": {"cached_tokens": cached},
        },
    })));
    pieces.push("data: [DONE]\n\n".to_owned());
    pieces
}

pub fn data(chunk: &Value) -> String {
    format!("data: {chunk}\n\n")
}

async fn serve(mut socket: TcpStream, answer: Option<Answer>, log: &Mutex<Log>) {
    let body = read_body(&mut socket).await;
    log.lock()
        .expect("the log")
        .bodies
        .push(serde_json::from_str(&body).unwrap_or(Value::Null));
    match answer {
        Some(Answer::Body(status, body)) => {
            let response = format!(
                "HTTP/1.1 {status} -\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            drop(socket.write_all(response.as_bytes()).await);
        }
        Some(Answer::Stream { pieces, pause }) => {
            if !stream(&mut socket, pieces, pause).await {
                log.lock().expect("the log").gone = true;
            }
        }
        None => panic!("the fake was asked more often than the test said"),
    }
    drop(socket.shutdown().await);
}

/// Writes the pieces, and answers `false` when the client went away first.
async fn stream(socket: &mut TcpStream, pieces: Vec<String>, pause: Duration) -> bool {
    let head =
        "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ntransfer-encoding: chunked\r\n\r\n";
    if socket.write_all(head.as_bytes()).await.is_err() {
        return false;
    }
    for piece in pieces {
        tokio::time::sleep(pause).await;
        if left(socket) {
            return false;
        }
        let chunk = format!("{:x}\r\n{piece}\r\n", piece.len());
        if socket.write_all(chunk.as_bytes()).await.is_err() {
            return false;
        }
    }
    socket.write_all(b"0\r\n\r\n").await.is_ok()
}

/// Whether the client is gone. It sends nothing after its request, so anything
/// readable is the end of the connection.
fn left(socket: &TcpStream) -> bool {
    let mut byte = [0u8; 1];
    match socket.try_read(&mut byte) {
        Ok(0) => true,
        Ok(_) => false,
        Err(error) => error.kind() != std::io::ErrorKind::WouldBlock,
    }
}

async fn read_body(socket: &mut TcpStream) -> String {
    let mut raw = Vec::new();
    let mut buffer = [0u8; 8192];
    while let Ok(read) = socket.read(&mut buffer).await {
        if read == 0 {
            break;
        }
        raw.extend_from_slice(&buffer[..read]);
        let Some(end) = raw.windows(4).position(|four| four == b"\r\n\r\n") else {
            continue;
        };
        let head = String::from_utf8_lossy(&raw[..end]).into_owned();
        if raw.len() >= end + 4 + length(&head) {
            return String::from_utf8_lossy(&raw[end + 4..]).into_owned();
        }
    }
    String::new()
}

fn length(head: &str) -> usize {
    head.lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, value)| value.trim().parse().ok())
        .unwrap_or_default()
}

/// The events of a `text/event-stream` body, each its name and its data.
pub(crate) fn events(body: &str) -> Vec<(String, Value)> {
    body.split("\n\n")
        .filter_map(|block| {
            let mut name = None;
            let mut data = None;
            for line in block.lines() {
                if let Some(found) = line.strip_prefix("event: ") {
                    name = Some(found.to_owned());
                }
                if let Some(found) = line.strip_prefix("data: ") {
                    data = Some(serde_json::from_str(found).unwrap());
                }
            }
            let (name, data): (String, Value) = (name?, data?);
            assert_eq!(data["type"], name.as_str());
            Some((name, data))
        })
        .collect()
}
