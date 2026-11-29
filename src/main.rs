use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use taverne::store::data_dir::check;
use taverne::store::data_dir::{DataDir, DataDirError};

const USAGE: &str = "usage: taverne | taverne check <folder> [--names]";

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    match args.as_slice() {
        [] => show_data_dir(),
        [word, folder, rest @ ..] if word == "check" => check_data_dir(Path::new(folder), rest),
        _ => {
            eprintln!("{USAGE}");
            ExitCode::FAILURE
        }
    }
}

fn show_data_dir() -> ExitCode {
    match DataDir::from_env() {
        Ok(data) => {
            println!("{} reads {}", taverne::NAME, data.user().display());
            ExitCode::SUCCESS
        }
        Err(error) => failed(&error),
    }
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
