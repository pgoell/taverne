use std::fs;
use std::path::Path;

use serde_json::{Map, Value};
use taverne::store::data_dir::Kind;
use taverne::store::presets::folder::Folder;

use crate::{Scratch, file};

const WINDOW: usize = 24;

/// Reads every preset SillyTavern ships in `tests/presets/<folder>`, writes it
/// back as it was read and again through `shape`, and reports every file whose
/// bytes changed.
///
/// A shipped file ends in a newline that `JSON.stringify(preset, null, 4)`
/// does not write, so that one byte is the only difference allowed.
pub fn check(folder: &str, kind: Kind, shape: impl Fn(&Map<String, Value>) -> Map<String, Value>) {
    let scratch = Scratch::new(folder);
    let data = scratch.open();
    let presets = Folder::new(&data, kind);
    let files = shipped(folder);
    assert!(!files.is_empty(), "no shipped presets under {folder}");

    let wrong: Vec<String> = files
        .iter()
        .filter_map(|(name, bytes)| {
            let want = bytes
                .strip_suffix(b"\n")
                .expect("a shipped preset ends in a newline");
            let read: Map<String, Value> =
                serde_json::from_slice(bytes).expect("a shipped preset is an object");
            presets.save(name, &read).expect("the preset is written");
            let as_read = file(&data, kind, name);
            presets
                .save(name, &shape(&read))
                .expect("the preset is written");
            let as_shaped = file(&data, kind, name);
            [("as read", as_read), ("as shaped", as_shaped)]
                .into_iter()
                .find(|(_, got)| got.as_slice() != want)
                .map(|(step, got)| format!("{name}.json {step}: {}", difference(want, &got)))
        })
        .collect();

    assert!(
        wrong.is_empty(),
        "{} of {} shipped presets changed:\n{}",
        wrong.len(),
        files.len(),
        wrong.join("\n")
    );
}

fn shipped(folder: &str) -> Vec<(String, Vec<u8>)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/presets")
        .join(folder);
    let mut found: Vec<(String, Vec<u8>)> = fs::read_dir(&dir)
        .unwrap_or_else(|_| panic!("{} is readable", dir.display()))
        .map(|entry| {
            let path = entry.expect("an entry").path();
            let name = path
                .file_stem()
                .expect("a file name")
                .to_string_lossy()
                .into_owned();
            let bytes = fs::read(&path).unwrap_or_else(|_| panic!("{} reads", path.display()));
            (name, bytes)
        })
        .collect();
    found.sort();
    found
}

fn difference(want: &[u8], got: &[u8]) -> String {
    let at = want
        .iter()
        .zip(got)
        .position(|(left, right)| left != right)
        .unwrap_or_else(|| want.len().min(got.len()));
    let window = |bytes: &[u8]| {
        let end = (at + WINDOW).min(bytes.len());
        let start = at.saturating_sub(WINDOW).min(end);
        String::from_utf8_lossy(&bytes[start..end]).into_owned()
    };
    format!(
        "at byte {at} of {} against {}\n  want {:?}\n  got  {:?}",
        want.len(),
        got.len(),
        window(want),
        window(got)
    )
}
