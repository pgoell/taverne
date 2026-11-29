use serde_json::json;
use taverne::prompt::world_info::activation::{Active, DepthGroup, Outlet};
use taverne::prompt::world_info::book::Role;

use crate::{activated, book, chat, settings, uids};

fn active(uid: i64, content: &str) -> Active {
    Active {
        book: "world".to_owned(),
        uid,
        content: content.to_owned(),
    }
}

#[test]
fn each_place_arrives_as_its_own_group() {
    let books = [book(&[
        json!({ "uid": 0, "position": 0, "constant": true, "content": "before" }),
        json!({ "uid": 1, "position": 1, "constant": true, "content": "after" }),
        json!({ "uid": 2, "position": 2, "constant": true, "content": "note top" }),
        json!({ "uid": 3, "position": 3, "constant": true, "content": "note bottom" }),
        json!({ "uid": 4, "position": 4, "depth": 3, "role": 1, "constant": true, "content": "in the chat" }),
        json!({ "uid": 5, "position": 5, "constant": true, "content": "examples top" }),
        json!({ "uid": 6, "position": 6, "constant": true, "content": "examples bottom" }),
        json!({ "uid": 7, "position": 7, "outletName": "notes", "constant": true, "content": "in the outlet" }),
    ])];

    let out = activated(&books, &chat(&["anything"]), &settings());

    assert_eq!(out.before, [active(0, "before")]);
    assert_eq!(out.after, [active(1, "after")]);
    assert_eq!(out.an_top, [active(2, "note top")]);
    assert_eq!(out.an_bottom, [active(3, "note bottom")]);
    assert_eq!(out.em_top, [active(5, "examples top")]);
    assert_eq!(out.em_bottom, [active(6, "examples bottom")]);
    assert_eq!(
        out.at_depth,
        [DepthGroup {
            depth: 3,
            role: Role::User,
            entries: vec![active(4, "in the chat")],
        }]
    );
    assert_eq!(
        out.outlets,
        [Outlet {
            name: "notes".to_owned(),
            entries: vec![active(7, "in the outlet")],
        }]
    );
    assert!(out.unsupported.is_empty());
    assert!(!out.over_budget);
}

#[test]
fn the_entries_of_one_depth_and_role_share_a_group() {
    let books = [book(&[
        json!({ "uid": 1, "order": 300, "position": 4, "depth": 4, "constant": true, "content": "first" }),
        json!({ "uid": 2, "order": 200, "position": 4, "depth": 4, "constant": true, "content": "second" }),
        json!({ "uid": 3, "order": 100, "position": 4, "depth": 4, "role": 2, "constant": true, "content": "third" }),
        json!({ "uid": 4, "order": 50, "position": 4, "depth": 2, "constant": true, "content": "fourth" }),
    ])];

    let out = activated(&books, &chat(&["anything"]), &settings());

    let found: Vec<(usize, Role, Vec<i64>)> = out
        .at_depth
        .iter()
        .map(|group| (group.depth, group.role, uids(&group.entries)))
        .collect();
    assert_eq!(
        found,
        [
            (4, Role::System, vec![2, 1]),
            (4, Role::Assistant, vec![3]),
            (2, Role::System, vec![4]),
        ]
    );
}

#[test]
fn an_entry_at_no_depth_of_its_own_lands_at_the_fourth_message() {
    let books = [book(&[
        json!({ "uid": 1, "position": 4, "constant": true, "content": "in the chat" }),
    ])];

    let out = activated(&books, &chat(&["anything"]), &settings());

    assert_eq!(out.at_depth[0].depth, 4);
    assert_eq!(out.at_depth[0].role, Role::System);
}

#[test]
fn the_entries_of_one_outlet_share_a_group() {
    let books = [book(&[
        json!({ "uid": 1, "order": 300, "position": 7, "outletName": "notes", "constant": true, "content": "first" }),
        json!({ "uid": 2, "order": 200, "position": 7, "outletName": "notes", "constant": true, "content": "second" }),
        json!({ "uid": 3, "order": 100, "position": 7, "outletName": "aside", "constant": true, "content": "third" }),
    ])];

    let out = activated(&books, &chat(&["anything"]), &settings());

    let found: Vec<(&str, Vec<i64>)> = out
        .outlets
        .iter()
        .map(|outlet| (outlet.name.as_str(), uids(&outlet.entries)))
        .collect();
    assert_eq!(found, [("notes", vec![1, 2]), ("aside", vec![3])]);
}

#[test]
fn an_outlet_entry_that_names_no_outlet_is_left_out() {
    let books = [book(&[
        json!({ "uid": 1, "position": 7, "constant": true, "content": "nowhere" }),
    ])];

    let out = activated(&books, &chat(&["anything"]), &settings());

    assert!(out.outlets.is_empty());
    assert!(out.before.is_empty());
}

#[test]
fn the_content_arrives_with_its_macros_resolved() {
    let books = [book(&[
        json!({ "uid": 1, "constant": true, "content": "{{char}} waits for {{user}}." }),
    ])];

    let out = activated(&books, &chat(&["anything"]), &settings());

    assert_eq!(out.before, [active(1, "Bob waits for Ada.")]);
}
