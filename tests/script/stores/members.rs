use serde_json::json;

use super::{Folder, failure, pipe};

/// A folder with the card `Ada`, two more cards, and a group holding the
/// three of them in that order.
fn crew(label: &str) -> (Folder, String) {
    let folder = Folder::new(label);
    folder.card("Bob");
    folder.card("Cleo");
    let group = folder.group("Crew", &["Ada.png", "Bob.png"]);
    (folder, group)
}

fn members(folder: &Folder, group: &str) -> Vec<String> {
    folder.read_group(group)["members"]
        .as_array()
        .expect("the members are a list")
        .iter()
        .filter_map(|one| one.as_str())
        .map(str::to_owned)
        .collect()
}

#[test]
fn member_add_puts_the_character_at_the_end_and_answers_its_name() {
    let (folder, group) = crew("member-add");

    assert_eq!(
        pipe(&folder, &format!("/member-add group={group} Cleo")),
        "Cleo"
    );

    assert_eq!(members(&folder, &group), ["Ada.png", "Bob.png", "Cleo.png"]);
}

#[test]
fn member_add_names_the_group_by_its_name_as_well_as_its_id() {
    let (folder, group) = crew("member-add-named");

    assert_eq!(pipe(&folder, "/memberadd group=Crew Cleo"), "Cleo");

    assert_eq!(members(&folder, &group).len(), 3);
}

#[test]
fn member_add_leaves_a_character_that_is_a_member_already() {
    let (folder, group) = crew("member-add-twice");

    assert_eq!(
        pipe(&folder, &format!("/member-add group={group} Ada")),
        "",
        "SillyTavern warns and adds nothing"
    );

    assert_eq!(members(&folder, &group), ["Ada.png", "Bob.png"]);
}

#[test]
fn member_add_answers_nothing_without_a_group() {
    let (folder, _) = crew("member-add-no-group");

    assert_eq!(
        pipe(&folder, "/member-add Cleo"),
        "",
        "outside a group SillyTavern's own command answers nothing"
    );
}

#[test]
fn member_remove_takes_the_member_out_by_index_or_by_name() {
    let (folder, group) = crew("member-remove");

    pipe(&folder, &format!("/member-remove group={group} 0"));
    assert_eq!(members(&folder, &group), ["Bob.png"]);

    pipe(&folder, &format!("/member-remove group={group} Bob"));
    assert_eq!(members(&folder, &group), [] as [&str; 0]);
}

#[test]
fn member_disable_and_enable_write_the_disabled_list() {
    let (folder, group) = crew("member-disable");

    pipe(&folder, &format!("/member-disable group={group} Bob"));
    assert_eq!(
        folder.read_group(&group)["disabled_members"],
        json!(["Bob.png"])
    );

    pipe(&folder, &format!("/member-enable group={group} Bob"));
    assert_eq!(folder.read_group(&group)["disabled_members"], json!([]));
}

#[test]
fn member_disable_twice_leaves_one_entry() {
    let (folder, group) = crew("member-disable-twice");

    pipe(&folder, &format!("/disable group={group} Bob"));
    pipe(&folder, &format!("/disable group={group} Bob"));

    assert_eq!(
        folder.read_group(&group)["disabled_members"],
        json!(["Bob.png"]),
        "a member is not listed twice"
    );
}

#[test]
fn member_up_and_down_swap_the_member_with_its_neighbour() {
    let (folder, group) = crew("member-move");

    pipe(&folder, &format!("/member-up group={group} Bob"));
    assert_eq!(members(&folder, &group), ["Bob.png", "Ada.png"]);

    pipe(&folder, &format!("/member-down group={group} Bob"));
    assert_eq!(members(&folder, &group), ["Ada.png", "Bob.png"]);
}

#[test]
fn member_up_leaves_the_first_member_where_it_is() {
    let (folder, group) = crew("member-up-first");

    pipe(&folder, &format!("/member-up group={group} 0"));

    assert_eq!(
        members(&folder, &group),
        ["Ada.png", "Bob.png"],
        "reorderGroupMember finds no neighbour to swap with"
    );
}

#[test]
fn member_down_leaves_the_last_member_where_it_is() {
    let (folder, group) = crew("member-down-last");

    pipe(&folder, &format!("/member-down group={group} 1"));

    assert_eq!(members(&folder, &group), ["Ada.png", "Bob.png"]);
}

#[test]
fn member_get_answers_the_field_it_was_asked_for() {
    let (folder, group) = crew("member-get");

    assert_eq!(
        pipe(&folder, &format!("/member-get group={group} 1")),
        "Bob"
    );
    assert_eq!(
        pipe(
            &folder,
            &format!("/member-get group={group} field=avatar 1")
        ),
        "Bob.png"
    );
    assert_eq!(
        pipe(
            &folder,
            &format!("/member-get group={group} field=index Bob")
        ),
        "1",
        "the index is the member's place in the group's own list"
    );
    assert_eq!(
        pipe(&folder, &format!("/member-get group={group} field=id Bob")),
        "1",
        "the id is the character's place in the character list, SillyTavern's chid"
    );
}

#[test]
fn member_get_answers_nothing_for_a_member_that_is_not_there() {
    let (folder, group) = crew("member-get-missing");

    assert_eq!(pipe(&folder, &format!("/member-get group={group} 9")), "");
    assert_eq!(
        pipe(&folder, &format!("/member-get group={group} Nobody")),
        ""
    );
}

#[test]
fn member_get_refuses_a_field_it_does_not_know() {
    let (folder, group) = crew("member-get-field");

    let error = failure(
        &folder,
        &format!("/member-get group={group} field=colour 0"),
    );

    assert!(error.to_string().contains("field="), "{error}");
}

#[test]
fn member_count_answers_how_many_members_the_group_has() {
    let (folder, group) = crew("member-count");

    assert_eq!(pipe(&folder, &format!("/member-count group={group}")), "2");
    assert_eq!(
        pipe(&folder, "/member-count"),
        "",
        "outside a group there is nothing to count"
    );
}

#[test]
fn a_member_is_named_by_its_avatar_key_as_well() {
    let (folder, group) = crew("member-avatar");

    assert_eq!(
        pipe(&folder, &format!("/member-get group={group} Bob.png")),
        "Bob"
    );
}

#[test]
fn a_member_is_named_by_its_nickname_after_every_name() {
    let (folder, group) = crew("member-nickname");
    folder.nickname("Bob", "Mara");
    let get = |named: &str| {
        pipe(
            &folder,
            &format!("/member-get group={group} field=avatar {named}"),
        )
    };
    assert_eq!(get("mara"), "Bob.png");

    folder.nickname("Ada", "Bob");
    assert_eq!(get("Bob"), "Bob.png");
}
