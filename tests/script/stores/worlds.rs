use serde_json::{Value, json};

use super::{Folder, failure, pipe};

/// A folder holding the lorebook `Atlas` with one entry in it, uid 0.
fn atlas(label: &str) -> Folder {
    let folder = Folder::new(label);
    folder.book(
        "Atlas",
        json!({
            "0": {
                "uid": 0,
                "key": ["engine"],
                "keysecondary": [],
                "comment": "The engine",
                "content": "The engine fills a hall.",
                "constant": false,
                "disable": false,
                "order": 100,
                "probability": 100,
                "sticky": 0,
                "cooldown": 0,
                "delay": 0,
            },
        }),
    );
    folder
}

#[test]
fn world_turns_a_book_on_and_off_in_the_global_selection() {
    let folder = atlas("world-select");

    pipe(&folder, "/world Atlas");
    assert_eq!(
        folder.read_settings()["world_info_settings"]["world_info"]["globalSelect"],
        json!(["Atlas"])
    );

    pipe(&folder, "/world Atlas");
    assert_eq!(
        folder.read_settings()["world_info_settings"]["world_info"]["globalSelect"],
        json!(["Atlas"]),
        "turning an already-selected book on does not duplicate it"
    );

    pipe(&folder, "/world state=off Atlas");
    assert_eq!(
        folder.read_settings()["world_info_settings"]["world_info"]["globalSelect"],
        json!([])
    );
}

#[test]
fn world_with_no_name_turns_every_book_off() {
    let folder = atlas("world-none");
    pipe(&folder, "/world Atlas");

    pipe(&folder, "/world");

    assert_eq!(
        folder.read_settings()["world_info_settings"]["world_info"]["globalSelect"],
        json!([]),
        "onWorldInfoChange with no name clears the selection"
    );
}

#[test]
fn world_leaves_out_a_name_no_book_has() {
    let folder = atlas("world-unknown");

    pipe(&folder, "/world Nowhere");

    assert_eq!(
        folder.read_settings()["world_info_settings"]["world_info"]["globalSelect"],
        json!([])
    );
}

#[test]
fn world_refuses_a_state_it_does_not_know() {
    let folder = atlas("world-state");

    let error = failure(&folder, "/world state=sideways Atlas");

    assert!(error.to_string().contains("world state"), "{error}");
}

#[test]
fn getglobalbooks_answers_the_selection_as_a_json_list() {
    let folder = atlas("global-books");

    assert_eq!(pipe(&folder, "/getglobalbooks"), "[]");

    pipe(&folder, "/world Atlas");
    assert_eq!(pipe(&folder, "/getglobalbooks"), r#"["Atlas"]"#);
}

#[test]
fn getchatbook_makes_a_book_for_the_chat_and_binds_it() {
    let folder = Folder::new("chat-book");

    let name = pipe(&folder, "/getchatbook");

    assert_eq!(name, "Chat Book Ada - 2026");
    assert!(folder.has_book(&name), "the book is on disk");
    assert_eq!(folder.read_metadata()["world_info"], json!(name));
    assert_eq!(
        pipe(&folder, "/getchatbook"),
        name,
        "the second call answers the book the chat is bound to"
    );
}

#[test]
fn getchatbook_takes_the_name_it_was_given() {
    let folder = Folder::new("chat-book-named");

    assert_eq!(pipe(&folder, "/getchatbook name=Atlas"), "Atlas");

    assert!(folder.has_book("Atlas"));
}

#[test]
fn getchatbook_makes_nothing_when_create_is_off() {
    let folder = Folder::new("chat-book-no-create");

    assert_eq!(pipe(&folder, "/getchatbook create=false"), "");

    assert_eq!(folder.read_metadata().get("world_info"), None);
}

#[test]
fn getcharbook_answers_the_book_the_card_names() {
    let folder = atlas("char-book");

    assert_eq!(pipe(&folder, "/getcharbook"), "");

    pipe(&folder, "/char-update world=Atlas");
    assert_eq!(pipe(&folder, "/getcharbook"), "Atlas");
}

#[test]
fn getcharbook_makes_the_cards_book_when_asked() {
    let folder = Folder::new("char-book-create");

    let name = pipe(&folder, "/getcharbook create=true");

    assert_eq!(name, "Character Book Ada");
    assert!(folder.has_book(&name));
    assert_eq!(folder.read_card("Ada").extensions.world, name);
}

#[test]
fn getcharbook_answers_the_extra_books_as_a_json_list() {
    let folder = atlas("char-book-additional");

    let name = pipe(&folder, "/getcharbook type=additional create=true");

    assert_eq!(name, r#"["Character Book Ada"]"#);
    assert_eq!(
        folder.read_settings()["world_info_settings"]["world_info"]["charLore"][0]["name"],
        json!("Ada"),
        "charLore keys a character by its avatar without the extension, as getCharaFilename does"
    );
    assert_eq!(
        pipe(&folder, "/getcharbook type=all"),
        r#"["Character Book Ada"]"#,
        "type=all lists the primary book and the extra ones, and the card names none"
    );
}

#[test]
fn getcharbook_answers_nothing_for_a_character_that_is_not_there() {
    let folder = atlas("char-book-missing");

    assert_eq!(pipe(&folder, "/getcharbook Nobody"), "");
}

#[test]
fn getcharbook_refuses_a_type_it_does_not_know() {
    let folder = atlas("char-book-type");

    let error = failure(&folder, "/getcharbook type=some");

    assert!(error.to_string().contains("primary"), "{error}");
}

#[test]
fn getpersonabook_answers_the_personas_book_and_makes_one_when_asked() {
    let folder = Folder::new("persona-book");
    pipe(&folder, "/persona-create name=Mara");

    assert_eq!(pipe(&folder, "/getpersonabook"), "");

    let name = pipe(&folder, "/getpersonabook create=true");
    assert_eq!(name, "Persona Book Mara");
    assert!(folder.has_book(&name));
    assert_eq!(pipe(&folder, "/getpersonabook"), name);
}

#[test]
fn getpersonabook_answers_nothing_without_a_persona() {
    let folder = Folder::new("persona-book-none");

    assert_eq!(pipe(&folder, "/getpersonabook create=true"), "");
}

#[test]
fn createentry_writes_an_entry_and_answers_its_uid() {
    let folder = atlas("create-entry");

    let uid = pipe(
        &folder,
        "/createentry file=Atlas key=boiler The boiler is cold.",
    );

    assert_eq!(uid, "1", "uid 0 is taken, so the free uid is 1");
    let entry = &folder.read_book("Atlas")["entries"]["1"];
    assert_eq!(entry["key"], json!(["boiler"]));
    assert_eq!(entry["content"], json!("The boiler is cold."));
    assert_eq!(
        entry["comment"],
        json!("boiler"),
        "a key= also becomes the entry's title"
    );
    assert_eq!(entry["addMemo"], json!(true));
}

#[test]
fn createentry_fills_the_fields_sillytavern_defaults() {
    let folder = atlas("create-entry-defaults");

    pipe(&folder, "/createentry file=Atlas nothing");

    let entry = &folder.read_book("Atlas")["entries"]["1"];
    assert_eq!(entry["order"], json!(100));
    assert_eq!(entry["probability"], json!(100));
    assert_eq!(entry["selective"], json!(true));
    assert_eq!(entry["useProbability"], json!(true));
    assert_eq!(
        entry.get("characterFilterNames"),
        None,
        "excludeFromTemplate keeps the filter's three fields out"
    );
}

#[test]
fn createentry_answers_nothing_for_a_book_that_is_not_there() {
    let folder = atlas("create-entry-missing");

    assert_eq!(pipe(&folder, "/createentry file=Nowhere nothing"), "");
}

#[test]
fn createentry_refuses_a_call_with_no_file() {
    let folder = atlas("create-entry-bare");

    let error = failure(&folder, "/createentry nothing");

    assert!(error.to_string().contains("file="), "{error}");
}

#[test]
fn findentry_answers_the_uid_of_the_entry_whose_field_holds_the_text() {
    let folder = atlas("find-entry");

    assert_eq!(pipe(&folder, "/findentry file=Atlas engine"), "0");
    assert_eq!(
        pipe(&folder, "/findentry file=Atlas ENGINE"),
        "0",
        "a key matches without regard to case"
    );
    assert_eq!(
        pipe(&folder, "/findentry file=Atlas field=content hall"),
        "0",
        "a field that holds the text within it matches too"
    );
    assert_eq!(pipe(&folder, "/findentry file=Atlas boiler"), "");
}

#[test]
fn findentry_prefers_the_entry_that_holds_the_text_whole() {
    let folder = atlas("find-entry-whole");
    pipe(&folder, "/createentry file=Atlas key=engine nothing");
    pipe(&folder, "/createentry file=Atlas key=engineer nothing");

    assert_eq!(
        pipe(&folder, "/findentry file=Atlas engineer"),
        "2",
        "the whole match wins over the entry whose key only holds the text"
    );
}

#[test]
fn getentryfield_answers_one_field_of_the_entry() {
    let folder = atlas("get-entry-field");

    assert_eq!(
        pipe(&folder, "/getentryfield file=Atlas 0"),
        "The engine fills a hall.",
        "content is the field it reads when none is named"
    );
    assert_eq!(
        pipe(&folder, "/getentryfield file=Atlas field=key 0"),
        r#"["engine"]"#,
        "a list comes back as JSON"
    );
    assert_eq!(
        pipe(&folder, "/getentryfield file=Atlas field=order 0"),
        "100"
    );
}

#[test]
fn getentryfield_answers_the_default_for_a_field_the_file_leaves_out() {
    let folder = atlas("get-entry-default");

    assert_eq!(
        pipe(&folder, "/getentryfield file=Atlas field=selective 0"),
        "true",
        "newWorldInfoEntryDefinition defaults selective to true"
    );
}

#[test]
fn getentryfield_answers_nothing_for_an_entry_or_field_that_is_not_there() {
    let folder = atlas("get-entry-missing");

    assert_eq!(pipe(&folder, "/getentryfield file=Atlas 9"), "");
    assert_eq!(
        pipe(&folder, "/getentryfield file=Atlas field=nonsense 0"),
        ""
    );
}

#[test]
fn setentryfield_writes_the_field_as_its_own_type() {
    let folder = atlas("set-entry-field");

    pipe(
        &folder,
        "/setentryfield file=Atlas uid=0 field=content A cold hall.",
    );
    pipe(&folder, "/setentryfield file=Atlas uid=0 field=key a,b");
    pipe(&folder, "/setentryfield file=Atlas uid=0 field=order 42");
    pipe(&folder, "/setentryfield file=Atlas uid=0 field=constant on");

    let entry = &folder.read_book("Atlas")["entries"]["0"];
    assert_eq!(entry["content"], json!("A cold hall."));
    assert_eq!(entry["key"], json!(["a", "b"]));
    assert_eq!(entry["order"], json!(42));
    assert_eq!(entry["constant"], json!(true));
}

#[test]
fn setentryfield_writes_the_three_fields_of_the_character_filter() {
    let folder = atlas("set-entry-filter");

    pipe(
        &folder,
        "/setentryfield file=Atlas uid=0 field=characterFilterNames Ada,Bob",
    );
    pipe(
        &folder,
        "/setentryfield file=Atlas uid=0 field=characterFilterExclude on",
    );

    let filter = &folder.read_book("Atlas")["entries"]["0"]["characterFilter"];
    assert_eq!(filter["names"], json!(["Ada", "Bob"]));
    assert_eq!(filter["tags"], json!([]));
    assert_eq!(filter["isExclude"], json!(true));
}

#[test]
fn setentryfield_keeps_a_key_the_file_carries_that_taverne_does_not_read() {
    let folder = Folder::new("set-entry-unknown");
    folder.book(
        "Atlas",
        json!({"0": {"uid": 0, "content": "x", "somethingElse": 7}}),
    );

    pipe(&folder, "/setentryfield file=Atlas uid=0 field=content y");

    assert_eq!(
        folder.read_book("Atlas")["entries"]["0"]["somethingElse"],
        json!(7),
        "a write goes through the file's own JSON, so every key survives"
    );
}

#[test]
fn setentryfield_refuses_a_call_with_no_uid_or_no_value() {
    let folder = atlas("set-entry-bare");

    let no_uid = failure(&folder, "/setentryfield file=Atlas field=content x");
    assert!(no_uid.to_string().contains("uid="), "{no_uid}");

    let no_value = failure(&folder, "/setentryfield file=Atlas uid=0 field=content");
    assert!(no_value.to_string().contains("value"), "{no_value}");
}

#[test]
fn wi_timed_effect_starts_and_drops_a_sticky_timer_for_the_chat() {
    let folder = Folder::new("timed-sticky");
    folder.book(
        "Atlas",
        json!({"0": {"uid": 0, "key": ["engine"], "content": "x", "sticky": 5}}),
    );

    assert_eq!(
        pipe(&folder, "/wi-get-timed-effect file=Atlas effect=sticky 0"),
        "false"
    );

    pipe(
        &folder,
        "/wi-set-timed-effect file=Atlas uid=0 effect=sticky on",
    );
    assert_eq!(
        pipe(&folder, "/wi-get-timed-effect file=Atlas effect=sticky 0"),
        "true"
    );
    let timer = &folder.read_metadata()["timedWorldInfo"]["sticky"]["Atlas.0"];
    assert_eq!(
        timer["start"],
        json!(2),
        "the timer is keyed by the book and the uid, and starts at the chat's length: {timer}"
    );
    assert_eq!(timer["end"], json!(7));

    pipe(
        &folder,
        "/wi-set-timed-effect file=Atlas uid=0 effect=sticky off",
    );
    assert_eq!(
        pipe(&folder, "/wi-get-timed-effect file=Atlas effect=sticky 0"),
        "false"
    );
}

#[test]
fn wi_timed_effect_answers_how_many_messages_are_left() {
    let folder = Folder::new("timed-number");
    folder.book(
        "Atlas",
        json!({"0": {"uid": 0, "key": ["engine"], "content": "x", "sticky": 5}}),
    );
    pipe(
        &folder,
        "/wi-set-timed-effect file=Atlas uid=0 effect=sticky on",
    );

    assert_eq!(
        pipe(
            &folder,
            "/wi-get-timed-effect file=Atlas effect=sticky format=number 0",
        ),
        "5",
        "the chat holds two messages and the timer runs five past them"
    );
}

#[test]
fn wi_timed_effect_leaves_an_entry_that_asks_for_no_such_timer_alone() {
    let folder = atlas("timed-none");

    pipe(
        &folder,
        "/wi-set-timed-effect file=Atlas uid=0 effect=sticky on",
    );

    assert_eq!(
        folder.read_metadata().get("timedWorldInfo"),
        None,
        "sticky is 0 on the entry, so there is no timer to start"
    );
}

#[test]
fn wi_timed_effect_refuses_a_delay() {
    let folder = atlas("timed-delay");

    let error = failure(
        &folder,
        "/wi-set-timed-effect file=Atlas uid=0 effect=delay on",
    );

    assert!(error.to_string().contains("sticky or cooldown"), "{error}");
}

#[test]
fn wi_timed_effect_answers_nothing_for_a_book_or_entry_that_is_not_there() {
    let folder = atlas("timed-missing");

    assert_eq!(
        pipe(&folder, "/wi-get-timed-effect file=Nowhere effect=sticky 0"),
        ""
    );
    assert_eq!(
        pipe(&folder, "/wi-get-timed-effect file=Atlas effect=sticky 9"),
        ""
    );
}

#[test]
fn a_book_the_commands_wrote_reads_back_as_json_the_file_holds() {
    let folder = atlas("book-shape");

    pipe(&folder, "/createentry file=Atlas key=boiler nothing");

    let book = folder.read_book("Atlas");
    let entries = book["entries"]
        .as_object()
        .expect("the entries are an object keyed by uid");
    assert_eq!(entries.len(), 2);
    assert!(
        entries.values().all(|entry| entry.get("uid").is_some()),
        "every entry carries its own uid: {:?}",
        Value::Object(entries.clone())
    );
    assert_eq!(book["entries"]["1"]["displayIndex"], json!(1));
}

#[test]
fn setentryfield_can_clear_nullable_fields_to_null() {
    let folder = atlas("set-entry-clear");

    pipe(&folder, "/setentryfield file=Atlas uid=0 field=scanDepth 5");
    assert_eq!(
        folder.read_book("Atlas")["entries"]["0"]["scanDepth"],
        json!(5)
    );

    pipe(
        &folder,
        "/setentryfield file=Atlas uid=0 field=scanDepth null",
    );
    assert_eq!(
        folder.read_book("Atlas")["entries"]["0"]["scanDepth"],
        Value::Null
    );

    pipe(
        &folder,
        "/setentryfield file=Atlas uid=0 field=caseSensitive on",
    );
    assert_eq!(
        folder.read_book("Atlas")["entries"]["0"]["caseSensitive"],
        json!(true)
    );

    pipe(
        &folder,
        "/setentryfield file=Atlas uid=0 field=caseSensitive null",
    );
    assert_eq!(
        folder.read_book("Atlas")["entries"]["0"]["caseSensitive"],
        Value::Null
    );
}

#[test]
fn findentry_searches_character_filter_fields() {
    let folder = atlas("find-entry-filter");
    pipe(
        &folder,
        "/setentryfield file=Atlas uid=0 field=characterFilterNames Ada,Bob",
    );

    assert_eq!(
        pipe(
            &folder,
            "/findentry file=Atlas field=characterFilterNames Bob"
        ),
        "0"
    );
}

#[test]
fn wi_timed_effect_sets_protected_true_so_the_next_scan_keeps_it() {
    let folder = Folder::new("timed-protected");
    folder.book(
        "Atlas",
        json!({"0": {"uid": 0, "key": ["engine"], "content": "x", "sticky": 5}}),
    );

    pipe(
        &folder,
        "/wi-set-timed-effect file=Atlas uid=0 effect=sticky on",
    );

    let timer = &folder.read_metadata()["timedWorldInfo"]["sticky"]["Atlas.0"];
    assert_eq!(timer["protected"], json!(true));
}

#[test]
fn a_malformed_book_is_refused_and_left_as_it_was() {
    for entries in [json!([]), json!("none"), json!(7)] {
        let folder = Folder::new("malformed-book");
        folder.book("Atlas", entries.clone());

        let refused = failure(&folder, "/createentry file=Atlas key=engine The hall.");

        assert!(refused.to_string().contains("malformed"), "{refused}");
        assert_eq!(folder.read_book("Atlas")["entries"], entries);
    }
}

#[test]
fn a_malformed_entry_is_refused_and_left_as_it_was() {
    for entry in [json!("text"), json!([1]), json!(null)] {
        for field in ["content", "characterFilterNames"] {
            let folder = Folder::new("malformed-entry");
            folder.book("Atlas", json!({"0": entry}));

            let refused = failure(
                &folder,
                &format!("/setentryfield file=Atlas uid=0 field={field} The hall."),
            );

            assert!(refused.to_string().contains("malformed"), "{refused}");
            assert_eq!(folder.read_book("Atlas")["entries"]["0"], entry);
        }
    }
}
