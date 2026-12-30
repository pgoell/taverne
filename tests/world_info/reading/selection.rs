use serde_json::{Value, json};
use taverne::format::card::{Card, Extensions};
use taverne::prompt::world_info::book::Group;

use super::Scratch;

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
fn a_book_with_no_file_is_an_error_to_load_and_left_out_of_a_selection() {
    let scratch = Scratch::new("missing");

    assert!(scratch.worlds().load("missing", Group::Global).is_err());
    assert!(selected(&scratch, None, Some("missing"), &["gone".to_owned()]).is_empty());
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
            ("persona-book".to_owned(), Group::Persona),
            ("ada-book".to_owned(), Group::Character),
            ("bob-book".to_owned(), Group::Character),
            ("extra-book".to_owned(), Group::Character),
            ("global-book".to_owned(), Group::Global),
        ]
    );

    let shared_global = vec!["persona-book".to_owned()];
    let persona_as_global: Vec<(String, Group)> = scratch
        .worlds()
        .selected_for(&taverne::store::worlds::Selection {
            cards: &[],
            extra: &[],
            chat_book: None,
            persona_book: Some("persona-book"),
            global: &shared_global,
        })
        .expect("selection succeeds")
        .into_iter()
        .map(|book| (book.name, book.group))
        .collect();
    assert_eq!(
        persona_as_global,
        [("persona-book".to_owned(), Group::Global)]
    );
}

#[test]
fn sanitized_extracted_book_is_not_duplicated_with_embedded_copy() {
    let scratch = Scratch::new("sanitized-dedup");
    scratch.write("Lore Town", &json!({ "entries": {} }));
    let mut ada = card(
        "Lore Town",
        Some(json!({
            "name": "Lore: Town",
            "entries": [{ "enabled": true, "keys": ["town"] }]
        })),
    );
    ada.name = "Ada".to_owned();
    assert_eq!(
        selected(&scratch, Some(&ada), None, &[]),
        [("Lore Town".to_owned(), Group::Character)]
    );

    scratch.write("Who's Lorebook", &json!({ "entries": {} }));
    let mut who = card(
        "Who's Lorebook",
        Some(json!({ "entries": [{ "enabled": true, "keys": ["who"] }] })),
    );
    who.name = "Who?".to_owned();
    assert_eq!(
        selected(&scratch, Some(&who), None, &[]),
        [("Who's Lorebook".to_owned(), Group::Character)]
    );
}
