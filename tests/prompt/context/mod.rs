use std::path::{Path, PathBuf};

mod handlebars;
mod preset;
mod story;

/// A fixture of this test, by its path under `tests/prompt/context`.
pub fn fixture(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/prompt/context")
        .join(path)
}

/// Reads a fixture, so that a missing or unreadable one names itself.
pub fn read(path: &str) -> String {
    let at = fixture(path);
    std::fs::read_to_string(&at).unwrap_or_else(|why| panic!("{}: {why}", at.display()))
}

/// Reports every row of `wrong` rather than only the first, so that one run
/// shows the whole picture.
pub fn report(wrong: &[String], total: usize) {
    assert!(
        wrong.is_empty(),
        "{} of {total} differ:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
