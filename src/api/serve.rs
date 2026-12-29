use std::future::pending;
use std::io;
use std::net::SocketAddr;
use std::path::Path;

use tokio::net::TcpListener;
use tracing::info;

use crate::api::app;
use crate::api::app::pages::{Pages, PagesError};
use crate::api::guard::Hosts;
use crate::api::state::Shared;
use crate::provider::chat::openrouter::client::BASE;
use crate::store::data_dir::{DataDir, DataDirError};
use crate::store::presets::default::{self, SeedError};

const ADDR_ENV: &str = "TAVERNE_ADDR";
const DEFAULT_ADDR: &str = "127.0.0.1:8000";
const HOSTS_ENV: &str = "TAVERNE_HOSTS";
const WEB_ENV: &str = "TAVERNE_WEB";

/// Why the server could not start, or could not go on.
#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error("{ADDR_ENV}={0:?} is no address; it takes one like {DEFAULT_ADDR}")]
    Addr(String),
    #[error(transparent)]
    Data(#[from] DataDirError),
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("{WEB_ENV}: {0}")]
    Pages(#[from] PagesError),
    #[error(transparent)]
    Seed(#[from] SeedError),
}

/// What the server needs to start, all of it from the environment.
#[derive(Clone, Debug)]
pub struct Config {
    addr: SocketAddr,
    data: DataDir,
    hosts: Hosts,
    pages: Option<Pages>,
}

impl Config {
    /// Reads `TAVERNE_ADDR`, `127.0.0.1:8000` when it is unset or empty, the
    /// data folder `TAVERNE_DATA` names (see [`DataDir::from_env`]), and
    /// `TAVERNE_HOSTS`, the comma-separated host names taverne answers to on
    /// top of the loopback names and the address it listens on (see
    /// [`Hosts`]), such as the name the reverse proxy serves it under, and
    /// `TAVERNE_WEB`, the folder of the built frontend to serve beside the
    /// API (see [`Pages`]); unset or empty, taverne serves the API alone.
    ///
    /// taverne serves one user and trusts no header for who is asking, so the
    /// address it listens on is the whole of its access control: keep it on
    /// localhost or a container network, behind the reverse proxy that asks
    /// for the login.
    pub fn from_env() -> Result<Self, StartError> {
        let set = std::env::var_os(ADDR_ENV).unwrap_or_default();
        let read = set.to_string_lossy();
        let text = if read.is_empty() {
            DEFAULT_ADDR
        } else {
            read.as_ref()
        };
        let addr = text
            .parse()
            .map_err(|_| StartError::Addr(text.to_owned()))?;
        let hosts = std::env::var(HOSTS_ENV).unwrap_or_default();
        let pages = std::env::var_os(WEB_ENV)
            .filter(|folder| !folder.is_empty())
            .map(|folder| Pages::open(Path::new(&folder)))
            .transpose()?;
        Ok(Self {
            addr,
            data: DataDir::from_env()?,
            hosts: Hosts::new(hosts.split(',')).with_address(addr.ip()),
            pages,
        })
    }
}

/// Serves taverne's API, and the frontend when the config names its folder, until SIGINT or SIGTERM, then ends the change feeds
/// and lets the answers already in flight finish before it returns. On the first run it sets the data
/// folder up first (see [`default::seed`]).
pub async fn serve(config: Config) -> Result<(), StartError> {
    first_run(&config.data)?;
    let listener = TcpListener::bind(config.addr).await?;
    announce(listener.local_addr()?, &config.data);
    let shared = Shared::new(config.data, BASE);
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
    info!(%addr, data = %data.user().display(), "taverne is listening");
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
