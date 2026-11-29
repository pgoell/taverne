use std::slice;

use serde_json::{Map, Value, json};
use taverne::prompt::macros::context::variables::Variables;
use taverne::prompt::macros::context::{Context, Message};
use taverne::prompt::tokens::TokenCounter;
use taverne::prompt::world_info::activation::{Activated, Active, Scan, Settings, activate};
use taverne::prompt::world_info::book::{Book, Group};

mod matching;
mod ordering;
mod places;
mod reading;
mod selecting;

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

/// A chat header with no timers in it, which is what a chat that has never
/// activated a timed entry holds.
pub fn header() -> Value {
    json!({})
}

/// Runs a scan of a plain reply against a throwaway chat header, so that a
/// table that does not care about the timers does not have to carry one.
pub fn activated(books: &[Book], chat: &Context, settings: &Settings) -> Activated {
    let mut held = header();
    scanned(books, chat, settings, &mut Scan::new(&mut held))
}

/// Runs a scan, leaving the timers in the header the scan names.
pub fn scanned(
    books: &[Book],
    chat: &Context,
    settings: &Settings,
    scan: &mut Scan<'_>,
) -> Activated {
    activate(
        books,
        chat,
        &mut Variables::default(),
        settings,
        &TokenCounter::new(),
        scan,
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
    checked(settings, rows, |books, chat, settings| {
        activated(books, chat, settings)
    });
}

/// Runs a table as [`check`] does, with `run` deciding how the scan is made,
/// so that a table can fix a seed or carry a character to filter on.
pub fn checked(
    settings: &Settings,
    rows: &[(&str, Value, &[&str], bool)],
    run: impl Fn(&[Book], &Context, &Settings) -> Activated,
) {
    let wrong: Vec<String> = rows
        .iter()
        .filter_map(|(shows, entry, messages, want)| {
            let out = run(&[book(slice::from_ref(entry))], &chat(messages), settings);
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
