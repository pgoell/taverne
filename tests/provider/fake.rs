use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::StreamExt;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use taverne::provider::backend::{Backend, Event, Events, Message, Request, Role};
use taverne::provider::chat::openrouter::client::Client;
use taverne::provider::error::ProviderError;
use taverne::provider::key::Key;
use taverne::provider::text::client::{Client as TextClient, Endpoint};

/// The key every test uses, so that a test can look for it in a log line, a
/// header or an error message.
pub(crate) const KEY: &str = "sk-or-v1-0123456789abcdef-test-secret";

/// What the fake answers with.
#[derive(Clone)]
pub(crate) enum Answer {
    /// A streamed body, written in these pieces with a pause between them, so
    /// a test chooses where a line or a JSON chunk is split.
    Stream(Vec<String>),
    /// A status and a whole body.
    Body(u16, String),
}

#[derive(Default)]
struct Log {
    head: String,
    body: String,
    written: usize,
    gone: bool,
}

/// OpenRouter's stand-in, on a port of its own.
pub(crate) struct Fake {
    base: String,
    log: Arc<Mutex<Log>>,
}

impl Fake {
    pub(crate) async fn start(answer: Answer) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let base = format!(
            "http://{}/api/v1",
            listener.local_addr().expect("an address")
        );
        let log = Arc::new(Mutex::new(Log::default()));
        let serving = Arc::clone(&log);
        tokio::spawn(async move {
            while let Ok((socket, _)) = listener.accept().await {
                serve(socket, answer.clone(), &serving).await;
            }
        });
        Self { base, log }
    }

    /// The API root it answers at.
    pub(crate) fn base(&self) -> &str {
        &self.base
    }

    pub(crate) fn client(&self) -> Client {
        Client::new(Key::new(KEY), self.base.clone())
    }

    /// A text completion client that talks to the fake as if it were
    /// `endpoint`. `key` is `None` for a server on the same machine, which
    /// usually asks for none.
    pub(crate) fn text(&self, endpoint: Endpoint, key: Option<&str>) -> TextClient {
        TextClient::new(endpoint, self.base.clone(), key.map(Key::new))
    }

    /// The request line and headers of the last request.
    pub(crate) fn head(&self) -> String {
        self.log.lock().expect("the log").head.clone()
    }

    /// The body of the last request.
    pub(crate) fn body(&self) -> String {
        self.log.lock().expect("the log").body.clone()
    }

    /// How many pieces of a streamed answer reached the client.
    pub(crate) fn written(&self) -> usize {
        self.log.lock().expect("the log").written
    }

    /// Whether the client closed the connection before the answer was over.
    pub(crate) async fn client_left(&self) -> bool {
        for _ in 0..200 {
            if self.log.lock().expect("the log").gone {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        false
    }
}

async fn serve(mut socket: TcpStream, answer: Answer, log: &Mutex<Log>) {
    let (head, body) = read_request(&mut socket).await;
    {
        let mut log = log.lock().expect("the log");
        log.head = head;
        log.body = body;
    }
    match answer {
        Answer::Body(status, body) => {
            let response = format!(
                "HTTP/1.1 {status} -\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = socket.write_all(response.as_bytes()).await;
        }
        Answer::Stream(pieces) => stream(&mut socket, pieces, log).await,
    }
    let _ = socket.shutdown().await;
}

async fn stream(socket: &mut TcpStream, pieces: Vec<String>, log: &Mutex<Log>) {
    let head =
        "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ntransfer-encoding: chunked\r\n\r\n";
    if socket.write_all(head.as_bytes()).await.is_err() {
        return;
    }
    for piece in pieces {
        if left(socket) {
            log.lock().expect("the log").gone = true;
            return;
        }
        let chunk = format!("{:x}\r\n{piece}\r\n", piece.len());
        if socket.write_all(chunk.as_bytes()).await.is_err() {
            log.lock().expect("the log").gone = true;
            return;
        }
        log.lock().expect("the log").written += 1;
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let _ = socket.write_all(b"0\r\n\r\n").await;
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

async fn read_request(socket: &mut TcpStream) -> (String, String) {
    let mut raw = Vec::new();
    let mut buffer = [0u8; 4096];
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
            return (head, String::from_utf8_lossy(&raw[end + 4..]).into_owned());
        }
    }
    (String::from_utf8_lossy(&raw).into_owned(), String::new())
}

fn length(head: &str) -> usize {
    head.lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, value)| value.trim().parse().ok())
        .unwrap_or_default()
}

/// Asks through the provider-neutral interface, so the tests use what the
/// prompt builder will use.
pub(crate) async fn drain(
    backend: &impl Backend,
    request: &Request,
) -> Result<Vec<Event>, ProviderError> {
    collect(backend.reply(request).await?).await
}

/// Reads a reply to its end, whatever asked for it.
pub(crate) async fn collect(mut events: Events) -> Result<Vec<Event>, ProviderError> {
    let mut all = Vec::new();
    while let Some(event) = events.next().await {
        all.push(event?);
    }
    Ok(all)
}

pub(crate) fn ask(text: &str) -> Request {
    Request::new("openai/gpt-4o-mini", vec![Message::text(Role::User, text)])
}

pub(crate) fn data(chunk: serde_json::Value) -> String {
    format!("data: {chunk}\n\n")
}
