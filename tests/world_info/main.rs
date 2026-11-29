use std::slice;

use serde_json::{Map, Value, json};
use taverne::prompt::macros::context::variables::Variables;
use taverne::prompt::macros::context::{Context, Message};
use taverne::prompt::tokens::TokenCounter;
use taverne::prompt::world_info::activation::{Activated, Active, Settings, activate};
use taverne::prompt::world_info::book::{Book, Group};

mod matching;
mod ordering;
mod places;
mod reading;

/// A world file holding `entries`, keyed the way SillyTavern writes it, read
/// as a global book named after `name`.
pub fn named_book(name: &str, group: Group, entries: &[Value]) -> Book {
    let fields: Map<String, Value> = entries
        .iter()
        .enumerate()
        .map(|(at, entry)| (at.to_string(), entry.clone()))
        .collect();
    Book::read(name, group, &json!({ "entries": fields }))
}

/// A global book named `world`.
pub fn book(entries: &[Value]) -> Book {
    named_book("world", Group::Global, entries)
}

/// A chat of `messages`, oldest last in the prompt sense: the list is in chat
/// order, so its last entry is the newest message. Every message is the
/// character's, so a scan depth reaches exactly as many of them as it names.
pub fn chat(messages: &[&str]) -> Context {
    Context {
        user: "Ada".to_owned(),
        char: "Bob".to_owned(),
        messages: messages
            .iter()
            .map(|text| Message {
                text: (*text).to_owned(),
                ..Message::default()
            })
            .collect(),
        ..Context::default()
    }
}

/// The settings the tables start from: SillyTavern's defaults, with the names
/// left out of the scan so that a row's message is the whole haystack.
pub fn settings() -> Settings {
    Settings {
        include_names: false,
        ..Settings::default()
    }
}

pub fn activated(books: &[Book], chat: &Context, settings: &Settings) -> Activated {
    activate(
        books,
        chat,
        &mut Variables::default(),
        settings,
        &TokenCounter::new(),
    )
}

/// The ids of a group's entries, in the order the group lists them.
pub fn uids(entries: &[Active]) -> Vec<i64> {
    entries.iter().map(|entry| entry.uid).collect()
}

/// Runs a table of `(what the row shows, the entry, the chat, whether the
/// entry activates)` and reports every row that disagrees, not just the first.
/// The entry goes before the character definition, where a row that names no
/// position puts it.
pub fn check(settings: &Settings, rows: &[(&str, Value, &[&str], bool)]) {
    let wrong: Vec<String> = rows
        .iter()
        .filter_map(|(shows, entry, messages, want)| {
            let out = activated(&[book(slice::from_ref(entry))], &chat(messages), settings);
            let got = !out.before.is_empty();
            (got != *want).then(|| format!("{shows}\n  want {want}, got {got}"))
        })
        .collect();
    assert!(
        wrong.is_empty(),
        "{} of {} rows differ:\n{}",
        wrong.len(),
        rows.len(),
        wrong.join("\n")
    );
}
