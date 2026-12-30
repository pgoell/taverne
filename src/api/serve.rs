use std::future::pending;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::path::Path;
use std::str::FromStr;
use std::time::Duration;

use tokio::net::TcpListener;
use tracing::info;

use crate::api::app;
use crate::api::app::pages::{Pages, PagesError};
use crate::api::guard::Hosts;
use crate::api::state::Shared;
use crate::provider::chat::openrouter::client::BASE;
use crate::store::data_dir::{DataDir, DataDirError};
use crate::store::presets::default::{self, SeedError};
use crate::store::settings::secrets::{SecretsCipher, SecretsKeyError};

const ADDR_ENV: &str = "TAVERNE_ADDR";
const DEFAULT_ADDR: &str = "127.0.0.1:8000";
const HEALTHCHECK_TIMEOUT: Duration = Duration::from_secs(2);
const HEALTHCHECK_MAX_STATUS_BYTES: u64 = 1024;
const HOSTS_ENV: &str = "TAVERNE_HOSTS";
const NO_WATCH_ENV: &str = "TAVERNE_NO_WATCH";
const WEB_ENV: &str = "TAVERNE_WEB";
const MAX_DISK_ENV: &str = "TAVERNE_MAX_DISK_BYTES";
const MAX_UPLOAD_ENV: &str = "TAVERNE_MAX_UPLOAD_BYTES";
const MAX_REPLIES_ENV: &str = "TAVERNE_MAX_CONCURRENT_REPLIES";
const MAX_VECTORS_ENV: &str = "TAVERNE_MAX_VECTORS";
const MAX_SCRIPT_STEPS_ENV: &str = "TAVERNE_MAX_SCRIPT_STEPS";
const SCRIPT_TIMEOUT_ENV: &str = "TAVERNE_SCRIPT_TIMEOUT_MS";

/// Why the `/api/health` probe failed.
#[derive(Debug, thiserror::Error)]
pub enum HealthcheckError {
    #[error("{ADDR_ENV}={0:?} is no address; it takes one like {DEFAULT_ADDR}")]
    Addr(String),
    #[error("healthcheck failed: {0}")]
    Io(#[from] io::Error),
    #[error("healthcheck answered {0:?}")]
    Status(String),
}

/// Why the server could not start, or could not go on.
#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error("{ADDR_ENV}={0:?} is no address; it takes one like {DEFAULT_ADDR}")]
    Addr(String),
    #[error("{var}={value:?} is no positive integer")]
    Limit { var: &'static str, value: String },
    #[error(transparent)]
    Data(#[from] DataDirError),
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("{WEB_ENV}: {0}")]
    Pages(#[from] PagesError),
    #[error(transparent)]
    SecretsKey(#[from] SecretsKeyError),
    #[error(transparent)]
    Seed(#[from] SeedError),
}

#[derive(Clone, Copy, Debug, Default)]
struct Limits {
    max_upload_bytes: Option<usize>,
    max_concurrent_replies: Option<usize>,
    max_script_steps: Option<usize>,
    script_timeout_ms: Option<u64>,
}

/// What the server needs to start, all of it from the environment.
#[derive(Clone, Debug)]
pub struct Config {
    addr: SocketAddr,
    data: DataDir,
    hosts: Hosts,
    pages: Option<Pages>,
    limits: Limits,
}

impl Config {
    /// Reads `TAVERNE_ADDR`, `127.0.0.1:8000` when it is unset or empty, the
    /// data folder `TAVERNE_DATA` names (see [`DataDir::from_env`]),
    /// `TAVERNE_NO_WATCH` (`1` or `true`, case-insensitive) to disable
    /// filesystem watching and run in sole-writer mode, `TAVERNE_HOSTS`, the
    /// comma-separated host names taverne answers to on top of the loopback
    /// names and the address it listens on (see [`Hosts`]), such as the name
    /// the reverse proxy serves it under, `TAVERNE_WEB`, the folder of the
    /// built frontend to serve beside the API (see [`Pages`]); unset or empty,
    /// taverne serves the API alone; `TAVERNE_SECRETS_KEY` or
    /// `TAVERNE_SECRETS_KEY_FILE` (see [`SecretsCipher::from_env`]) for
    /// optional encryption at rest of `secrets.json`; and optional resource
    /// quota variables (`TAVERNE_MAX_DISK_BYTES`, `TAVERNE_MAX_UPLOAD_BYTES`,
    /// `TAVERNE_MAX_CONCURRENT_REPLIES`, `TAVERNE_MAX_VECTORS`,
    /// `TAVERNE_MAX_SCRIPT_STEPS`, `TAVERNE_SCRIPT_TIMEOUT_MS`).
    ///
    /// taverne serves one user and trusts no header for who is asking, so the
    /// address it listens on is the whole of its access control: keep it on
    /// localhost or a container network, behind the reverse proxy that asks
    /// for the login.
    pub fn from_env() -> Result<Self, StartError> {
        let addr = addr_from_env().map_err(StartError::Addr)?;
        let hosts = std::env::var(HOSTS_ENV).unwrap_or_default();
        let pages = std::env::var_os(WEB_ENV)
            .filter(|folder| !folder.is_empty())
            .map(|folder| Pages::open(Path::new(&folder)))
            .transpose()?;
        let mut data = DataDir::from_env()?;
        if let Some(cipher) = SecretsCipher::from_env()? {
            data = data.with_secrets_cipher(cipher);
        }
        if no_watch() {
            data = data.without_watch();
        }
        if let Some(max_disk) = positive_env::<u64>(MAX_DISK_ENV)? {
            data = data.with_max_disk_bytes(max_disk);
        }
        if let Some(max_vectors) = positive_env::<usize>(MAX_VECTORS_ENV)? {
            data = data.with_max_vectors(max_vectors);
        }
        let limits = Limits {
            max_upload_bytes: positive_env(MAX_UPLOAD_ENV)?,
            max_concurrent_replies: positive_env(MAX_REPLIES_ENV)?,
            max_script_steps: positive_env(MAX_SCRIPT_STEPS_ENV)?,
            script_timeout_ms: positive_env(SCRIPT_TIMEOUT_ENV)?,
        };
        Ok(Self {
            addr,
            data,
            hosts: Hosts::new(hosts.split(',')).with_address(addr.ip()),
            pages,
            limits,
        })
    }
}

fn positive_env<T>(var: &'static str) -> Result<Option<T>, StartError>
where
    T: FromStr + PartialEq + Default,
{
    let Some(raw) = std::env::var_os(var) else {
        return Ok(None);
    };
    let text = raw.to_string_lossy();
    if text.is_empty() {
        return Ok(None);
    }
    match text.parse::<T>() {
        Ok(value) if value != T::default() => Ok(Some(value)),
        _ => Err(StartError::Limit {
            var,
            value: text.into_owned(),
        }),
    }
}

fn addr_from_env() -> Result<SocketAddr, String> {
    let set = std::env::var_os(ADDR_ENV).unwrap_or_default();
    let read = set.to_string_lossy();
    let text = if read.is_empty() {
        DEFAULT_ADDR
    } else {
        read.as_ref()
    };
    text.parse().map_err(|_| text.to_owned())
}

/// Probes `GET /api/health` on the address `TAVERNE_ADDR` names (or
/// `127.0.0.1:8000` when unset), for container healthchecks without `curl`.
pub fn healthcheck() -> Result<(), HealthcheckError> {
    let addr = addr_from_env().map_err(HealthcheckError::Addr)?;
    probe_health(addr)
}

/// Probes `GET /api/health` on `addr`, substituting loopback when `addr` is
/// unspecified, and succeeds only on an HTTP 200 status line.
pub fn probe_health(addr: SocketAddr) -> Result<(), HealthcheckError> {
    let target = loopback_target(addr);
    let mut stream = TcpStream::connect_timeout(&target, HEALTHCHECK_TIMEOUT)?;
    stream.set_read_timeout(Some(HEALTHCHECK_TIMEOUT))?;
    stream.set_write_timeout(Some(HEALTHCHECK_TIMEOUT))?;
    let request = format!(
        "GET /api/health HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
        host_header(target)
    );
    stream.write_all(request.as_bytes())?;
    stream.flush()?;
    let mut status = String::new();
    BufReader::new(stream.take(HEALTHCHECK_MAX_STATUS_BYTES)).read_line(&mut status)?;
    let line = status.trim_end_matches(['\r', '\n']);
    let http1 = line.starts_with("HTTP/1.1 ") || line.starts_with("HTTP/1.0 ");
    if http1 && matches!(line.split_whitespace().nth(1), Some("200")) {
        return Ok(());
    }
    Err(HealthcheckError::Status(line.to_owned()))
}

fn loopback_target(addr: SocketAddr) -> SocketAddr {
    match addr.ip() {
        IpAddr::V4(ip) if ip.is_unspecified() => {
            SocketAddr::from((Ipv4Addr::LOCALHOST, addr.port()))
        }
        IpAddr::V6(ip) if ip.is_unspecified() => {
            SocketAddr::from((Ipv6Addr::LOCALHOST, addr.port()))
        }
        _ => addr,
    }
}

fn host_header(addr: SocketAddr) -> String {
    match addr.ip() {
        IpAddr::V4(ip) => format!("{ip}:{}", addr.port()),
        IpAddr::V6(ip) => format!("[{ip}]:{}", addr.port()),
    }
}

/// Serves taverne's API, and the frontend when the config names its folder, until SIGINT or SIGTERM, then ends the change feeds
/// and lets the answers already in flight finish before it returns. On the first run it sets the data
/// folder up first (see [`default::seed`]).
pub async fn serve(config: Config) -> Result<(), StartError> {
    first_run(&config.data)?;
    let listener = TcpListener::bind(config.addr).await?;
    announce(listener.local_addr()?, &config.data);
    let mut shared = Shared::new(config.data, BASE);
    if let Some(max_upload) = config.limits.max_upload_bytes {
        shared = shared.with_max_upload_bytes(max_upload);
    }
    if let Some(max_replies) = config.limits.max_concurrent_replies {
        shared = shared.with_max_concurrent_replies(max_replies);
    }
    if let Some(max_steps) = config.limits.max_script_steps {
        shared = shared.with_max_script_steps(max_steps);
    }
    if let Some(timeout_ms) = config.limits.script_timeout_ms {
        shared = shared.with_script_timeout(Duration::from_millis(timeout_ms));
    }
    let warming = shared.clone();
    tokio::task::spawn_blocking(move || {
        if let Err(failed) = warming.index() {
            tracing::warn!(%failed, "the index did not warm at startup");
        }
    });
    let changes = shared.changes().clone();
    let app = match config.pages {
        Some(pages) => app::site(shared, config.hosts, pages),
        None => app::router(shared, config.hosts),
    };
    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            signalled().await;
            changes.close();
        })
        .await?;
    info!("taverne stopped");
    Ok(())
}

fn first_run(data: &DataDir) -> Result<(), SeedError> {
    if default::seed(data)? {
        info!(
            preset = default::NAME,
            "first run: wrote settings.json and selected the shipped chat completion preset"
        );
    }
    Ok(())
}

fn announce(addr: SocketAddr, data: &DataDir) {
    info!(
        %addr,
        data = %data.user().display(),
        secrets_encrypted = data.secrets_cipher().is_some(),
        watch = !data.is_sole_writer(),
        "taverne is listening"
    );
}

fn no_watch() -> bool {
    parse_flag(std::env::var_os(NO_WATCH_ENV).as_deref())
}

fn parse_flag(value: Option<&std::ffi::OsStr>) -> bool {
    value.is_some_and(|value| {
        let text = value.to_string_lossy();
        let trimmed = text.trim();
        trimmed == "1" || trimmed.eq_ignore_ascii_case("true")
    })
}

async fn signalled() {
    tokio::select! {
        () = interrupted() => {}
        () = terminated() => {}
    }
}

async fn interrupted() {
    if tokio::signal::ctrl_c().await.is_err() {
        pending::<()>().await;
    }
}

#[cfg(unix)]
async fn terminated() {
    use tokio::signal::unix::{SignalKind, signal};

    match signal(SignalKind::terminate()) {
        Ok(mut signals) => {
            signals.recv().await;
        }
        Err(_) => pending::<()>().await,
    }
}

#[cfg(not(unix))]
async fn terminated() {
    pending::<()>().await;
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;

    use super::parse_flag;

    #[test]
    fn no_watch_flag_accepts_one_and_case_insensitive_true() {
        for enabled in ["1", "true", "TRUE", "True", " true ", " 1 "] {
            assert!(parse_flag(Some(OsStr::new(enabled))), "{enabled:?}");
        }
        assert!(!parse_flag(None));
        for disabled in ["", "0", "false", "FALSE", "no", "yes"] {
            assert!(!parse_flag(Some(OsStr::new(disabled))), "{disabled:?}");
        }
    }
}
