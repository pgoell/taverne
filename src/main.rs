use std::ffi::OsString;
use std::io::{IsTerminal, stderr};
use std::path::Path;
use std::process::ExitCode;

use taverne::api::app;
use taverne::api::serve::{Config, StartError, healthcheck, serve};
use taverne::store::data_dir::check;
use taverne::store::data_dir::{DataDir, DataDirError};
use tracing_subscriber::EnvFilter;

const USAGE: &str =
    "usage: taverne | taverne openapi | taverne healthcheck | taverne check <folder> [--names]";

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    match args.as_slice() {
        [] => served().await,
        [word] if word == "openapi" => {
            print!("{}", app::document());
            ExitCode::SUCCESS
        }
        [word] if word == "healthcheck" => check_health(),
        [word, folder, rest @ ..] if word == "check" => check_data_dir(Path::new(folder), rest),
        _ => {
            eprintln!("{USAGE}");
            ExitCode::FAILURE
        }
    }
}

fn check_health() -> ExitCode {
    match healthcheck() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{}: {error}", taverne::NAME);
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

fn check_data_dir(root: &Path, rest: &[OsString]) -> ExitCode {
    let names = match rest {
        [] => false,
        [flag] if flag == "--names" => true,
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    let data = match DataDir::open(root) {
        Ok(data) => data,
        Err(error) => return failed(&error),
    };
    let report = check::check(&data);
    print!("{}", report.render(names));
    if report.failed() {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn failed(error: &DataDirError) -> ExitCode {
    eprintln!("{error}");
    ExitCode::FAILURE
}
