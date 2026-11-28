use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};
use taverne::prompt::macros::context::Context;
use taverne::prompt::template::instruct::Instruct;

mod format;
mod macros;
mod round_trip;
mod stops;
mod variants;

/// The folder holding the instruct presets SillyTavern 1.19.0 ships, copied
/// from `default/content/presets/instruct`.
pub fn presets() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/instruct/presets")
}

/// Every preset file, sorted by name.
pub fn files() -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(presets())
        .expect("the presets folder")
        .map(|entry| entry.expect("a preset entry").path())
        .filter(|path| path.extension().is_some_and(|kind| kind == "json"))
        .collect();
    found.sort();
    found
}

/// The preset `name`, with the keys of `patch`, a JSON object or the empty
/// string, written over it. The tables use this to reach a field combination no
/// shipped preset carries.
pub fn preset(name: &str, patch: &str) -> Instruct {
    let text = fs::read_to_string(presets().join(format!("{name}.json")))
        .unwrap_or_else(|why| panic!("reading the preset {name}: {why}"));
    let mut fields: Map<String, Value> = serde_json::from_str(&text)
        .unwrap_or_else(|why| panic!("parsing the preset {name}: {why}"));
    if !patch.is_empty() {
        let over: Map<String, Value> = serde_json::from_str(patch).expect("a patch object");
        fields.extend(over);
    }
    Instruct::from_value(&Value::Object(fields))
}

/// The names the recorded strings were taken with.
pub const USER: &str = "Ada";
pub const CHAR: &str = "Bob";

pub fn context() -> Context {
    Context {
        user: USER.to_owned(),
        char: CHAR.to_owned(),
        ..Context::default()
    }
}

/// Reports every row of a table that disagrees, not just the first.
pub fn report(wrong: Vec<String>, rows: usize) {
    assert!(
        wrong.is_empty(),
        "{} of {rows} rows differ:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
