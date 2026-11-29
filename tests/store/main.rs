use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use taverne::store::data_dir::DataDir;

mod characters;
mod chats;
mod check;
mod data_dir;
mod index;
mod settings;

/// A folder of its own for one test, removed when the test ends, sealed or not.
pub struct Scratch {
    pub root: PathBuf,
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

    pub fn data(&self) -> PathBuf {
        let data = self.root.join("data");
        fs::create_dir_all(&data).expect("a data folder");
        data
    }

    pub fn open(&self) -> DataDir {
        DataDir::open(&self.data()).expect("the data folder opens")
    }

    /// Takes write permission from the data folder and everything in it, so
    /// that a write fails rather than lands.
    pub fn seal(&self) {
        permit(&self.data(), true);
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        permit(&self.root, false);
        drop(fs::remove_dir_all(&self.root));
    }
}

fn permit(path: &Path, read_only: bool) {
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            permit(&entry.path(), read_only);
        }
    }
    if let Ok(found) = fs::metadata(path) {
        let mut how = found.permissions();
        how.set_readonly(read_only);
        drop(fs::set_permissions(path, how));
    }
}

/// The names in `folder`, sorted, so that a test can say what is left there.
pub fn names(folder: &Path) -> Vec<String> {
    let mut found: Vec<String> = fs::read_dir(folder)
        .expect("the folder is readable")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    found.sort();
    found
}
