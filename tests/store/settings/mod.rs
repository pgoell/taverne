use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use taverne::store::data_dir::DataDir;
use taverne::store::settings::file::Settings;

mod encryption;
mod file;
mod personas;
mod secrets;
mod tags;

/// A `settings.json` as SillyTavern writes it: four-space indent, no trailing
/// newline, and the keys taverne reads among keys it knows nothing about.
pub const STORED: &str = include_str!("settings.json");

pub fn stored() -> Settings {
    Settings::parse(STORED).expect("the fixture parses")
}

pub struct Scratch {
    root: PathBuf,
}

impl Scratch {
    pub fn new(label: &str) -> Self {
        static MADE: AtomicU64 = AtomicU64::new(0);
        let turn = MADE.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("taverne-{}-{label}-{turn}", std::process::id()));
        drop(fs::remove_dir_all(&root));
        fs::create_dir_all(&root).expect("a scratch folder");
        Self { root }
    }

    pub fn open(&self) -> DataDir {
        let data = self.root.join("data");
        fs::create_dir_all(&data).expect("a data folder");
        DataDir::open(&data).expect("the data folder opens")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.root));
    }
}
