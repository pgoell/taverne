use std::process::ExitCode;

use taverne::store::data_dir::DataDir;

fn main() -> ExitCode {
    match DataDir::from_env() {
        Ok(data) => {
            println!("{} reads {}", taverne::NAME, data.user().display());
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
