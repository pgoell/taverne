use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Value, json};
use taverne::format::card::{Card, Extensions};
use taverne::prompt::world_info::book::{
    Book, CharacterFilter, Entry, Group, Logic, Place, Role, Source,
};
use taverne::store::data_dir::{DataDir, Kind};
use taverne::store::worlds::Worlds;

use taverne::prompt::world_info::activation::Scan;

use crate::{activated, book, chat, header, scanned, settings, uids};

struct Scratch {
    root: PathBuf,
    dir: DataDir,
}

impl Scratch {
    fn new(label: &str) -> Self {
        static MADE: AtomicU64 = AtomicU64::new(0);
        let turn = MADE.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("taverne-wi-{}-{label}-{turn}", std::process::id()));
        drop(fs::remove_dir_all(&root));
        fs::create_dir_all(&root).expect("a scratch folder");
        let dir = DataDir::open(&root).expect("the data folder opens");
        Self { root, dir }
    }

    fn write(&self, name: &str, raw: &Value) {
        let path = self
            .dir
            .file(Kind::Worlds, &[&format!("{name}.json")])
            .expect("a world file path");
        let text = raw.to_string();
        self.dir
            .write(&path, &mut text.as_bytes())
            .expect("the world file is written");
    }

    fn worlds(&self) -> Worlds<'_> {
        Worlds::new(&self.dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.root));
    }
}

fn entries_of(raw: &Value) -> Vec<Entry> {
    Book::read("lore", Group::Global, raw).entries
}

/// A card that names `world` and carries `character_book`.
fn card(world: &str, character_book: Option<Value>) -> Card {
    Card {
        name: "Ada".to_owned(),
        character_book,
        extensions: Extensions {
            world: world.to_owned(),
            ..Extensions::default()
        },
        ..Card::default()
    }
}

fn selected(
    scratch: &Scratch,
    card: Option<&Card>,
    chat_book: Option<&str>,
    global: &[String],
) -> Vec<(String, Group)> {
    scratch
        .worlds()
        .selected(card, chat_book, global)
        .expect("the books are read")
        .into_iter()
        .map(|book| (book.name, book.group))
        .collect()
}

#[test]
fn a_world_file_reads_every_field_the_pass_uses() {
    let scratch = Scratch::new("fields");
    scratch.write(
        "lore",
        &json!({ "entries": { "0": {
            "uid": 7,
            "key": ["sword", "blade"],
            "keysecondary": ["rust"],
            "comment": "The sword",
            "content": "It is sharp.",
            "constant": true,
            "selective": true,
            "selectiveLogic": 3,
            "order": 42,
            "position": 4,
            "depth": 6,
            "role": 2,
            "disable": false,
            "ignoreBudget": true,
            "scanDepth": 5,
            "caseSensitive": true,
            "matchWholeWords": false,
            "useGroupScoring": true,
            "matchPersonaDescription": true,
            "matchScenario": true,
            "matchCreatorNotes": false,
            "probability": 40,
            "useProbability": true,
            "group": "weapons, sharp",
            "groupOverride": true,
            "groupWeight": 25,
            "preventRecursion": true,
            "excludeRecursion": true,
            "delayUntilRecursion": 2,
            "sticky": 3,
            "cooldown": 4,
            "delay": 5,
            "triggers": ["normal", "continue"],
            "characterFilter": { "names": ["Bob"], "tags": ["t1"], "isExclude": true },
        } } }),
    );

    let found = scratch
        .worlds()
        .load("lore", Group::Chat)
        .expect("the book");

    assert_eq!(found.name, "lore");
    assert_eq!(found.group, Group::Chat);
    assert_eq!(
        found.entries,
        [Entry {
            uid: 7,
            keys: vec!["sword".to_owned(), "blade".to_owned()],
            secondary_keys: vec!["rust".to_owned()],
            title: "The sword".to_owned(),
            content: "It is sharp.".to_owned(),
            constant: true,
            selective: true,
            logic: Logic::AndAll,
            order: 42,
            place: Place::AtDepth {
                depth: 6,
                role: Role::Assistant,
            },
            ignore_budget: true,
            scan_depth: Some(5),
            case_sensitive: Some(true),
            match_whole_words: Some(false),
            use_group_scoring: Some(true),
            sources: vec![Source::PersonaDescription, Source::Scenario],
            probability: 40,
            use_probability: true,
            group: "weapons, sharp".to_owned(),
            group_override: true,
            group_weight: 25,
            prevent_recursion: true,
            exclude_recursion: true,
            delay_until_recursion: 2,
            sticky: 3,
            cooldown: 4,
            delay: 5,
            character_filter: Some(CharacterFilter {
                names: vec!["Bob".to_owned()],
                tags: vec!["t1".to_owned()],
                is_exclude: true,
            }),
            triggers: vec!["normal".to_owned(), "continue".to_owned()],
            ..Entry::default()
        }]
    );
    assert_eq!(found.entries[0].groups(), ["weapons", "sharp"]);
}

#[test]
fn a_timer_a_world_file_leaves_at_null_or_zero_is_switched_off() {
    let entry = |raw: Value| entries_of(&json!({ "entries": { "0": raw } })).remove(0);

    assert_eq!(entry(json!({ "sticky": null })).sticky, 0);
    assert_eq!(entry(json!({ "sticky": 0 })).sticky, 0);
    assert_eq!(entry(json!({ "sticky": -4 })).sticky, 0);
    assert_eq!(entry(json!({ "sticky": 4 })).sticky, 4);
    assert_eq!(
        entry(json!({ "delayUntilRecursion": true })).delay_until_recursion,
        1
    );
    assert_eq!(
        entry(json!({ "delayUntilRecursion": false })).delay_until_recursion,
        0
    );
    assert_eq!(
        entry(json!({ "delayUntilRecursion": 3 })).delay_until_recursion,
        3
    );
    assert!(entry(json!({ "group": "," })).groups().is_empty());
}

#[test]
fn a_field_a_world_file_leaves_out_takes_sillytaverns_default() {
    let found = entries_of(&json!({ "entries": { "3": { "key": ["sword"] } } }));

    assert_eq!(
        found,
        [Entry {
            uid: 3,
            keys: vec!["sword".to_owned()],
            ..Entry::default()
        }]
    );
    assert_eq!(Entry::default().order, 100);
    assert!(Entry::default().selective);
    assert_eq!(Entry::default().place, Place::Before);
}

#[test]
fn a_world_file_without_entries_reads_as_an_empty_book() {
    assert!(entries_of(&json!({})).is_empty());
    assert!(entries_of(&json!({ "entries": [] })).is_empty());
    assert!(entries_of(&json!({ "entries": { "0": 5 } })).is_empty());
}

#[test]
fn a_book_with_no_file_is_an_error_to_load_and_left_out_of_a_selection() {
    let scratch = Scratch::new("missing");

    assert!(scratch.worlds().load("missing", Group::Global).is_err());
    assert!(selected(&scratch, None, Some("missing"), &["gone".to_owned()]).is_empty());
}

#[test]
fn a_cards_lorebook_reads_through_the_spec_names() {
    let raw = json!({ "name": "Ada's lore", "entries": [{
        "id": 4,
        "keys": ["sword"],
        "secondary_keys": ["rust"],
        "name": "The sword",
        "comment": "a note from the creator",
        "content": "It is sharp.",
        "enabled": true,
        "insertion_order": 7,
        "constant": true,
        "selective": true,
        "position": "before_char",
        "extensions": {
            "selectiveLogic": 2,
            "scan_depth": 9,
            "case_sensitive": true,
            "match_whole_words": false,
        },
    }] });

    let found = Book::from_character_book("Ada", Group::Character, &raw);

    assert_eq!(found.name, "Ada's lore");
    assert_eq!(
        found.entries,
        [Entry {
            uid: 4,
            keys: vec!["sword".to_owned()],
            secondary_keys: vec!["rust".to_owned()],
            title: "The sword".to_owned(),
            content: "It is sharp.".to_owned(),
            constant: true,
            selective: true,
            logic: Logic::NotAny,
            order: 7,
            place: Place::Before,
            scan_depth: Some(9),
            case_sensitive: Some(true),
            match_whole_words: Some(false),
            ..Entry::default()
        }]
    );
}

#[test]
fn a_cards_entry_takes_its_place_from_the_extensions_and_then_from_the_spec() {
    let entry = |position: Value, extensions: Value| json!({ "name": "book", "entries": [{ "enabled": true, "position": position, "extensions": extensions }] });
    let place = |raw: Value| {
        Book::from_character_book("Ada", Group::Character, &raw).entries[0]
            .place
            .clone()
    };

    assert_eq!(place(entry(json!("before_char"), json!({}))), Place::Before);
    assert_eq!(place(entry(json!("after_char"), json!({}))), Place::After);
    assert_eq!(place(entry(json!(null), json!({}))), Place::After);
    assert_eq!(
        place(entry(
            json!("before_char"),
            json!({ "position": 4, "depth": 3, "role": 1 })
        )),
        Place::AtDepth {
            depth: 3,
            role: Role::User,
        }
    );
}

#[test]
fn a_cards_entry_is_on_only_when_the_spec_says_it_is_enabled() {
    let disabled = |entry: Value| {
        Book::from_character_book("Ada", Group::Character, &json!({ "entries": [entry] })).entries
            [0]
        .disabled
    };

    assert!(!disabled(json!({ "enabled": true })));
    assert!(disabled(json!({ "enabled": false })));
    assert!(disabled(json!({})));
}

#[test]
fn a_cards_lorebook_without_a_name_is_named_after_the_card() {
    let raw = json!({ "entries": [{ "enabled": true, "keys": ["sword"] }] });

    let found = Book::from_character_book("Ada", Group::Character, &raw);

    assert_eq!(found.name, "Ada");
    assert_eq!(found.entries[0].uid, 0);
    assert_eq!(found.entries[0].title, "");
}

#[test]
fn the_books_of_a_chat_come_from_the_chat_the_card_and_the_global_selection() {
    let scratch = Scratch::new("selection");
    for name in ["chat-lore", "card-lore", "global-lore", "other-lore"] {
        scratch.write(name, &json!({ "entries": {} }));
    }
    let card = card("card-lore", None);

    let found = selected(
        &scratch,
        Some(&card),
        Some("chat-lore"),
        &["global-lore".to_owned(), "other-lore".to_owned()],
    );

    assert_eq!(
        found,
        [
            ("chat-lore".to_owned(), Group::Chat),
            ("card-lore".to_owned(), Group::Character),
            ("global-lore".to_owned(), Group::Global),
            ("other-lore".to_owned(), Group::Global),
        ]
    );
}

#[test]
fn a_book_two_selections_name_is_read_once() {
    let scratch = Scratch::new("shared");
    scratch.write("shared", &json!({ "entries": {} }));
    let card = card("shared", None);

    let as_global = selected(&scratch, Some(&card), None, &["shared".to_owned()]);
    let as_chat = selected(&scratch, Some(&card), Some("shared"), &[]);

    assert_eq!(as_global, [("shared".to_owned(), Group::Global)]);
    assert_eq!(as_chat, [("shared".to_owned(), Group::Chat)]);
}

#[test]
fn the_book_a_card_carries_comes_after_the_one_it_names() {
    let scratch = Scratch::new("carried");
    scratch.write("card-lore", &json!({ "entries": {} }));
    scratch.write("global-lore", &json!({ "entries": {} }));
    let carried = json!({ "name": "carried", "entries": [{ "enabled": true, "keys": ["sword"] }] });
    let card = card("card-lore", Some(carried));

    let found = selected(&scratch, Some(&card), None, &["global-lore".to_owned()]);

    assert_eq!(
        found,
        [
            ("card-lore".to_owned(), Group::Character),
            ("carried".to_owned(), Group::Character),
            ("global-lore".to_owned(), Group::Global),
        ]
    );
}

#[test]
fn a_carried_book_whose_name_a_selected_file_has_is_left_to_the_file() {
    let scratch = Scratch::new("imported");
    scratch.write("card-lore", &json!({ "entries": {} }));
    let carried =
        json!({ "name": "card-lore", "entries": [{ "enabled": true, "keys": ["sword"] }] });
    let card = card("card-lore", Some(carried));

    let found = selected(&scratch, Some(&card), None, &[]);

    assert_eq!(found, [("card-lore".to_owned(), Group::Character)]);
}

#[test]
fn an_empty_carried_book_is_left_out() {
    let scratch = Scratch::new("empty-carried");
    let card = card("", Some(json!({ "name": "carried", "entries": [] })));

    assert!(selected(&scratch, Some(&card), None, &[]).is_empty());
}

#[test]
fn a_vectorized_entry_activates_on_its_keys_and_when_a_vector_search_names_it() {
    let books = [book(&[
        json!({ "uid": 1, "key": ["sword"], "vectorized": true }),
        json!({ "uid": 2, "key": ["shield"], "vectorized": true }),
        json!({ "uid": 3, "key": ["helmet"], "vectorized": true }),
        json!({ "uid": 4, "key": ["boots"], "disable": true }),
    ])];
    assert!(books[0].entries[0].vectorized);
    let mut held = header();
    let mut scan = Scan {
        forced: vec![("world".to_owned(), 2), ("world".to_owned(), 4)],
        ..Scan::new(&mut held)
    };

    let out = scanned(&books, &chat(&["a sword here"]), &settings(), &mut scan);

    assert_eq!(uids(&out.before), [2, 1]);
}

#[test]
fn a_cards_entry_reads_the_new_fields_from_its_extensions() {
    let raw = json!({ "entries": [{
        "id": 1,
        "enabled": true,
        "keys": ["sword"],
        "extensions": {
            "probability": 30,
            "group": "weapons",
            "group_override": true,
            "group_weight": 7,
            "use_group_scoring": true,
            "prevent_recursion": true,
            "exclude_recursion": true,
            "delay_until_recursion": 2,
            "sticky": 3,
            "cooldown": 4,
            "delay": 5,
            "ignore_budget": true,
            "triggers": ["swipe"],
            "match_character_depth_prompt": true,
            "outlet_name": "notes",
            "position": 7,
        },
    }] });

    let found = Book::from_character_book("Ada", Group::Character, &raw)
        .entries
        .remove(0);

    assert_eq!(
        found,
        Entry {
            uid: 1,
            keys: vec!["sword".to_owned()],
            place: Place::Outlet("notes".to_owned()),
            ignore_budget: true,
            use_group_scoring: Some(true),
            sources: vec![Source::CharacterDepthPrompt],
            probability: 30,
            group: "weapons".to_owned(),
            group_override: true,
            group_weight: 7,
            prevent_recursion: true,
            exclude_recursion: true,
            delay_until_recursion: 2,
            sticky: 3,
            cooldown: 4,
            delay: 5,
            triggers: vec!["swipe".to_owned()],
            ..Entry::default()
        }
    );
}

#[test]
fn an_entry_of_a_card_book_activates_like_one_of_a_world_file() {
    let raw = json!({ "name": "carried", "entries": [{
        "id": 2,
        "enabled": true,
        "keys": ["sword"],
        "content": "It is sharp.",
        "position": "after_char",
    }] });
    let books = [Book::from_character_book("Ada", Group::Character, &raw)];

    let out = activated(&books, &chat(&["a sword here"]), &settings());

    assert_eq!(uids(&out.after), [2]);
    assert_eq!(out.after[0].book, "carried");
    assert_eq!(out.after[0].content, "It is sharp.");
}

#[test]
fn a_missing_external_book_does_not_shadow_an_embedded_book_of_the_same_name() {
    let scratch = Scratch::new("missing-shadow");
    let carried =
        json!({ "name": "card-lore", "entries": [{ "enabled": true, "keys": ["sword"] }] });
    let card = card("card-lore", Some(carried));

    let found = selected(&scratch, Some(&card), None, &[]);

    assert_eq!(found, [("card-lore".to_owned(), Group::Character)]);
}

#[test]
fn an_imported_nameless_book_is_not_loaded_twice_with_its_embedded_copy() {
    let scratch = Scratch::new("imported-nameless");
    scratch.write("Ada's Lorebook", &json!({ "entries": {} }));
    let mut ada = card(
        "Ada's Lorebook",
        Some(json!({ "entries": [{ "enabled": true, "keys": ["sword"] }] })),
    );
    ada.name = "Ada".to_owned();

    let found = selected(&scratch, Some(&ada), None, &[]);

    assert_eq!(found, [("Ada's Lorebook".to_owned(), Group::Character)]);
}

#[test]
fn selected_for_includes_persona_extra_and_all_group_member_books() {
    let scratch = Scratch::new("selected-for");
    for name in [
        "chat-book",
        "ada-book",
        "bob-book",
        "extra-book",
        "persona-book",
        "global-book",
    ] {
        scratch.write(name, &json!({ "entries": {} }));
    }
    let ada = card("ada-book", None);
    let bob = card("bob-book", None);
    let cards = [&ada, &bob];
    let extra = vec!["extra-book".to_owned()];
    let global = vec!["global-book".to_owned()];

    let found: Vec<(String, Group)> = scratch
        .worlds()
        .selected_for(&taverne::store::worlds::Selection {
            cards: &cards,
            extra: &extra,
            chat_book: Some("chat-book"),
            persona_book: Some("persona-book"),
            global: &global,
        })
        .expect("selection succeeds")
        .into_iter()
        .map(|book| (book.name, book.group))
        .collect();

    assert_eq!(
        found,
        [
            ("chat-book".to_owned(), Group::Chat),
            ("ada-book".to_owned(), Group::Character),
            ("bob-book".to_owned(), Group::Character),
            ("extra-book".to_owned(), Group::Character),
            ("persona-book".to_owned(), Group::Character),
            ("global-book".to_owned(), Group::Global),
        ]
    );
}

#[test]
fn from_character_book_reads_comment_fallback_null_extensions_and_object_entries() {
    let raw = json!({
        "entries": {
            "0": {
                "enabled": true,
                "keys": ["sword"],
                "comment": "Fallback title",
                "case_sensitive": true,
                "position": "after_char",
                "extensions": { "position": null }
            }
        }
    });

    let found = Book::from_character_book("Ada", Group::Character, &raw);

    assert_eq!(found.entries.len(), 1);
    assert_eq!(found.entries[0].title, "Fallback title");
    assert_eq!(found.entries[0].case_sensitive, Some(true));
    assert_eq!(found.entries[0].place, Place::After);
}

#[test]
fn lorebook_conversion_preserves_null_ids_name_fallback_and_selective_default() {
    let raw = json!({
        "entries": [
            { "id": null, "name": "First", "keys": ["a"], "secondary_keys": ["b"], "enabled": true },
            { "id": null, "comment": "Second", "enabled": true },
            { "id": 1, "name": "ExplicitOne", "enabled": true }
        ]
    });

    let converted = taverne::format::lorebook::from_character_book(&raw);
    let entries = converted["entries"].as_object().unwrap();

    assert_eq!(entries.len(), 3);
    assert_eq!(entries["0"]["comment"], "First");
    assert_eq!(entries["0"]["selective"], true);
    assert_eq!(entries["1"]["comment"], "ExplicitOne");
    assert_eq!(entries["2"]["comment"], "Second");
    assert_eq!(entries["2"]["key"], json!([]));
    assert_eq!(entries["2"]["order"], 100);
}
