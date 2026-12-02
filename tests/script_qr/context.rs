//! The commands over the sets a quick reply offers under its own button.

use serde_json::json;

use crate::{Scene, field};

fn two_sets(label: &str) -> Scene {
    let scene = Scene::new(label);
    scene.holding("Mine", "Greet", "/setvar key=a one", json!({}));
    scene.holding("Other", "Wave", "/setvar key=b two", json!({}));
    scene
}

#[test]
fn qr_contextadd_offers_the_other_set_under_the_reply() {
    let scene = two_sets("qr-contextadd");

    scene.pipe("/qr-contextadd set=Mine label=Greet chain=true Other");

    assert_eq!(
        field(&scene, "Mine", 0, "contextList"),
        json!([{"set": "Other", "isChained": true}])
    );
}

#[test]
fn qr_contextadd_leaves_the_chain_off_where_the_call_says_nothing() {
    let scene = two_sets("qr-contextadd-chain");

    scene.pipe("/qr-contextadd set=Mine label=Greet Other");

    assert_eq!(
        field(&scene, "Mine", 0, "contextList"),
        json!([{"set": "Other", "isChained": false}])
    );
}

#[test]
fn qr_contextadd_answers_nothing_for_a_set_no_file_carries() {
    let scene = two_sets("qr-contextadd-missing");

    assert_eq!(
        scene.pipe("/qr-contextadd set=Mine label=Greet Nowhere"),
        ""
    );
    assert_eq!(field(&scene, "Mine", 0, "contextList"), json!([]));
}

#[test]
fn qr_contextdel_takes_the_other_set_out_again() {
    let scene = two_sets("qr-contextdel");
    scene.pipe("/qr-contextadd set=Mine label=Greet Other");

    scene.pipe("/qr-contextdel set=Mine label=Greet Other");

    assert_eq!(field(&scene, "Mine", 0, "contextList"), json!([]));
}

#[test]
fn qr_contextclear_empties_the_menu_of_the_reply_it_names() {
    let scene = two_sets("qr-contextclear");
    scene.holding("Third", "Nod", "/setvar key=c three", json!({}));
    scene.pipe("/qr-contextadd set=Mine label=Greet Other");
    scene.pipe("/qr-contextadd set=Mine label=Greet Third");

    scene.pipe("/qr-contextclear set=Mine Greet");

    assert_eq!(field(&scene, "Mine", 0, "contextList"), json!([]));
}
