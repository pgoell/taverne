use std::slice;

use serde_json::{Value, json};
use taverne::prompt::macros::context::Context;

use super::with;
use crate::{book, chat, settings};

const NOTES: &str = "the creator mentions spoilers";
const DEPTH: &str = "she still remembers the war";

/// A chat whose one message matches no key, so that only a text outside the
/// chat can activate an entry.
fn told() -> Context {
    Context {
        persona: "the persona knows gardening".to_owned(),
        description: "the character knows baking".to_owned(),
        personality: "the character is cheerful".to_owned(),
        scenario: "they meet at a market".to_owned(),
        ..chat(&["nothing of note"])
    }
}

fn fires(entry: &Value) -> bool {
    let books = [book(slice::from_ref(entry))];
    let out = with(&books, &told(), &settings(), |scan| {
        scan.creator_notes = NOTES.to_owned();
        scan.depth_prompt = DEPTH.to_owned();
    });
    !out.before.is_empty()
}

#[test]
fn an_entry_scans_a_text_outside_the_chat_only_when_it_asks_for_it() {
    let rows: [(&str, Value, bool); 15] = [
        (
            "the persona description, asked for",
            json!({ "key": ["gardening"], "matchPersonaDescription": true }),
            true,
        ),
        (
            "the persona description, not asked for",
            json!({ "key": ["gardening"] }),
            false,
        ),
        (
            "the character description, asked for",
            json!({ "key": ["baking"], "matchCharacterDescription": true }),
            true,
        ),
        (
            "the character description, not asked for",
            json!({ "key": ["baking"] }),
            false,
        ),
        (
            "the character personality, asked for",
            json!({ "key": ["cheerful"], "matchCharacterPersonality": true }),
            true,
        ),
        (
            "the character personality, not asked for",
            json!({ "key": ["cheerful"] }),
            false,
        ),
        (
            "the depth prompt, asked for",
            json!({ "key": ["war"], "matchCharacterDepthPrompt": true }),
            true,
        ),
        (
            "the depth prompt, not asked for",
            json!({ "key": ["war"] }),
            false,
        ),
        (
            "the scenario, asked for",
            json!({ "key": ["market"], "matchScenario": true }),
            true,
        ),
        (
            "the scenario, not asked for",
            json!({ "key": ["market"] }),
            false,
        ),
        (
            "the creator notes, asked for",
            json!({ "key": ["spoilers"], "matchCreatorNotes": true }),
            true,
        ),
        (
            "the creator notes, not asked for",
            json!({ "key": ["spoilers"] }),
            false,
        ),
        (
            "a source answers only its own flag",
            json!({ "key": ["gardening"], "matchScenario": true }),
            false,
        ),
        (
            "several sources at once",
            json!({ "key": ["spoilers", "market"], "matchScenario": true, "matchCreatorNotes": true }),
            true,
        ),
        (
            "a scan depth of zero leaves the sources out as well",
            json!({ "key": ["gardening"], "matchPersonaDescription": true, "scanDepth": 0 }),
            false,
        ),
    ];

    let wrong: Vec<&str> = rows
        .iter()
        .filter(|(_, entry, want)| fires(entry) != *want)
        .map(|(shows, _, _)| *shows)
        .collect();
    assert!(wrong.is_empty(), "rows differ: {wrong:?}");
}

#[test]
fn a_key_still_has_to_be_in_the_text_the_entry_scans() {
    let books = [book(&[
        json!({ "uid": 1, "key": ["nothing"], "matchPersonaDescription": true }),
    ])];

    let out = with(&books, &told(), &settings(), |_| {});

    assert_eq!(out.before.len(), 1);
}
