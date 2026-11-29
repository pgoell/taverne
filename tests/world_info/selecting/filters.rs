use serde_json::json;

use super::with;
use crate::{book, chat, checked, settings, uids};

/// The character the rows are scanned for, and the one tag it carries.
const CHARACTER: &str = "Bob";
const TAG: &str = "friendly";

#[test]
fn a_character_filter_weighs_the_names_and_the_tags_on_their_own() {
    checked(
        &settings(),
        &[
            (
                "no filter lets every character in",
                json!({ "constant": true }),
                &["anything"],
                true,
            ),
            (
                "a filter that names the character lets it in",
                json!({ "constant": true, "characterFilter": { "names": ["Bob"] } }),
                &["anything"],
                true,
            ),
            (
                "a filter that names another character shuts it out",
                json!({ "constant": true, "characterFilter": { "names": ["Cid"] } }),
                &["anything"],
                false,
            ),
            (
                "an exclude filter that names the character shuts it out",
                json!({ "constant": true, "characterFilter": { "names": ["Bob"], "isExclude": true } }),
                &["anything"],
                false,
            ),
            (
                "an exclude filter that names another character lets it in",
                json!({ "constant": true, "characterFilter": { "names": ["Cid"], "isExclude": true } }),
                &["anything"],
                true,
            ),
            (
                "a filter that names neither a character nor a tag filters nothing",
                json!({ "constant": true, "characterFilter": { "names": [], "tags": [] } }),
                &["anything"],
                true,
            ),
            (
                "a filter that names a tag the character carries lets it in",
                json!({ "constant": true, "characterFilter": { "tags": ["friendly"] } }),
                &["anything"],
                true,
            ),
            (
                "a filter that names a tag the character lacks shuts it out",
                json!({ "constant": true, "characterFilter": { "tags": ["gruff"] } }),
                &["anything"],
                false,
            ),
            (
                "an exclude filter that names a carried tag shuts it out",
                json!({ "constant": true, "characterFilter": { "tags": ["friendly"], "isExclude": true } }),
                &["anything"],
                false,
            ),
            (
                "a filter that names both has to pass both",
                json!({ "constant": true, "characterFilter": { "names": ["Bob"], "tags": ["gruff"] } }),
                &["anything"],
                false,
            ),
        ],
        |books, chat, settings| {
            with(books, chat, settings, |scan| {
                scan.character = CHARACTER.to_owned();
                scan.tags = vec![TAG.to_owned()];
            })
        },
    );
}

#[test]
fn a_trigger_list_holds_the_entry_to_the_generations_it_names() {
    checked(
        &settings(),
        &[
            (
                "an entry that names no trigger fires for every generation",
                json!({ "constant": true }),
                &["anything"],
                true,
            ),
            (
                "an empty trigger list fires for every generation",
                json!({ "constant": true, "triggers": [] }),
                &["anything"],
                true,
            ),
            (
                "an entry that names the generation fires",
                json!({ "constant": true, "triggers": ["normal"] }),
                &["anything"],
                true,
            ),
            (
                "an entry that names another generation does not",
                json!({ "constant": true, "triggers": ["swipe"] }),
                &["anything"],
                false,
            ),
            (
                "one of several named generations is enough",
                json!({ "constant": true, "triggers": ["swipe", "normal"] }),
                &["anything"],
                true,
            ),
        ],
        |books, chat, settings| with(books, chat, settings, |_| {}),
    );
}

#[test]
fn a_scan_of_another_generation_fires_the_entries_that_name_it() {
    let books = [book(&[
        json!({ "uid": 1, "order": 200, "constant": true, "triggers": ["swipe"] }),
        json!({ "uid": 2, "order": 100, "constant": true, "triggers": ["normal"] }),
    ])];

    let out = with(&books, &chat(&["anything"]), &settings(), |scan| {
        scan.trigger = "swipe".to_owned();
    });

    assert_eq!(uids(&out.before), [1]);
}
