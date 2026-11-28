use std::io::{IsTerminal, stderr};
use std::process::ExitCode;

use taverne::api::app;
use taverne::api::serve::{Config, StartError, serve};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> ExitCode {
    let command = std::env::args().nth(1);
    match command.as_deref() {
        None => served().await,
        Some("openapi") => {
            print!("{}", app::document());
            ExitCode::SUCCESS
        }
        Some(word) => {
            eprintln!(
                "{}: no command {word:?}. `openapi` writes the OpenAPI document to stdout; \
                 no command at all serves the API.",
                taverne::NAME
            );
            ExitCode::FAILURE
        }
    }
}

async fn served() -> ExitCode {
    logs();
    match started().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{}: {error}", taverne::NAME);
            ExitCode::FAILURE
        }
    }
}

async fn started() -> Result<(), StartError> {
    serve(Config::from_env()?).await
}

/// Sends the logs to stderr, at `RUST_LOG`'s level or `info`. Colour only
/// where a person is watching, so a log a container or a file collects stays
/// plain text to read and to grep.
fn logs() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(stderr)
        .with_ansi(stderr().is_terminal())
        .init();
}
