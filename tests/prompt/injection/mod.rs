use std::path::Path;

use serde_json::Value;
use taverne::prompt::macros::context::Context;
use taverne::store::settings::personas::{Persona, Position, Role};

mod golden;
mod note;
mod places;
mod summary;
mod vectors;

/// Reads a fixture of this test, by its path under `tests/prompt/injection`,
/// so that a missing or unreadable one names itself.
pub fn read(path: &str) -> String {
    let at = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/prompt/injection")
        .join(path);
    std::fs::read_to_string(&at).unwrap_or_else(|why| panic!("{}: {why}", at.display()))
}

/// The inputs the goldens were recorded from.
pub fn cases() -> Value {
    serde_json::from_str(&read("golden/cases.json")).expect("the cases parse")
}

/// The two names every case is written with.
pub fn context() -> Context {
    Context {
        user: "Ada".to_owned(),
        char: "Zoe".to_owned(),
        ..Context::default()
    }
}

/// A persona with a description and somewhere to put it, and nothing else.
pub fn persona(description: &str, position: Position, depth: i64, role: Role) -> Persona {
    Persona {
        avatar: "ada.png".to_owned(),
        name: "Ada".to_owned(),
        description: description.to_owned(),
        position,
        depth,
        role,
        lorebook: String::new(),
        title: String::new(),
    }
}
