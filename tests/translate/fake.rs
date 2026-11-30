use std::sync::{Arc, Mutex};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// One request the stand-in was sent.
#[derive(Clone, Debug)]
pub(crate) struct Sent {
    pub(crate) head: String,
    pub(crate) body: String,
}

impl Sent {
    /// Whether the request line or a header holds `text`, whatever its case.
    pub(crate) fn heads(&self, text: &str) -> bool {
        self.head.to_lowercase().contains(&text.to_lowercase())
    }
}

/// A translation service's stand-in, on a port of its own. It answers the
/// same status and body every time, and keeps every request it was sent, so a
/// test reads the shape the backend sent.
pub(crate) struct Fake {
    base: String,
    sent: Arc<Mutex<Vec<Sent>>>,
}

impl Fake {
    pub(crate) async fn start(status: u16, body: &str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let base = format!("http://{}", listener.local_addr().expect("an address"));
        let sent = Arc::new(Mutex::new(Vec::new()));
        let keeping = Arc::clone(&sent);
        let answer = body.to_owned();
        tokio::spawn(async move {
            while let Ok((socket, _)) = listener.accept().await {
                serve(socket, status, &answer, &keeping).await;
            }
        });
        Self { base, sent }
    }

    /// An answer every request gets.
    pub(crate) async fn answering(body: &str) -> Self {
        Self::start(200, body).await
    }

    /// The root a Google or DeepL backend is pointed at.
    pub(crate) fn base(&self) -> String {
        self.base.clone()
    }

    /// The whole URL a LibreTranslate backend asks at, which is what the
    /// `libre_url` secret holds.
    pub(crate) fn url(&self) -> String {
        format!("{}/translate", self.base)
    }

    pub(crate) fn sent(&self) -> Vec<Sent> {
        self.sent.lock().expect("the log").clone()
    }

    /// The one request the stand-in was sent.
    #[track_caller]
    pub(crate) fn only(&self) -> Sent {
        let sent = self.sent();
        assert_eq!(sent.len(), 1, "one request was sent");
        sent.into_iter().next().expect("a request")
    }
}

async fn serve(mut socket: TcpStream, status: u16, body: &str, log: &Mutex<Vec<Sent>>) {
    let (head, sent) = read_request(&mut socket).await;
    log.lock().expect("the log").push(Sent { head, body: sent });
    let answer = format!(
        "HTTP/1.1 {status} -\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = socket.write_all(answer.as_bytes()).await;
    let _ = socket.shutdown().await;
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
