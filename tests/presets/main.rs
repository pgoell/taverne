use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use taverne::store::data_dir::{DataDir, Kind};

mod chat_completion;
mod shipped;

struct Scratch {
    root: PathBuf,
}

impl Scratch {
    fn new(label: &str) -> Self {
        static MADE: AtomicU64 = AtomicU64::new(0);
        let turn = MADE.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("taverne-{}-{label}-{turn}", std::process::id()));
        drop(fs::remove_dir_all(&root));
        fs::create_dir_all(root.join("data")).expect("a scratch folder");
        Self { root }
    }

    fn open(&self) -> DataDir {
        DataDir::open(&self.root.join("data")).expect("the data folder opens")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.root));
    }
}

/// The bytes of the file `name` under `kind`, which only a save can have put
/// there.
fn file(data: &DataDir, kind: Kind, name: &str) -> Vec<u8> {
    let path = data.path(kind).join(format!("{name}.json"));
    fs::read(&path).unwrap_or_else(|_| panic!("{} is there", path.display()))
}
