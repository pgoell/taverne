use crate::Scene;

/// A chat whose last message is the character's and already holds two swipes,
/// the second of which is the one on show.
const SWIPED: &str = concat!(
    r#"{"user_name":"User","character_name":"Ada","chat_metadata":{"integrity":"abc"}}"#,
    "\n",
    r#"{"name":"User","is_user":true,"is_system":false,"mes":"Hello, Ada.","extra":{}}"#,
    "\n",
    r#"{"name":"Ada","is_user":false,"is_system":false,"mes":"Second.","extra":{},"#,
    r#""swipe_id":1,"swipes":["First.","Second."],"swipe_info":[{},{}]}"#,
);

/// A chat whose last message is the character's and holds no swipes yet.
const PLAIN: &str = concat!(
    r#"{"user_name":"User","character_name":"Ada","chat_metadata":{"tainted":true}}"#,
    "\n",
    r#"{"name":"User","is_user":true,"is_system":false,"mes":"Hello, Ada.","extra":{}}"#,
    "\n",
    r#"{"name":"Ada","is_user":false,"is_system":false,"mes":"Only.","extra":{}}"#,
);

/// A chat whose last message is the user's, which SillyTavern does not swipe.
const BY_USER: &str = concat!(
    r#"{"user_name":"User","character_name":"Ada","chat_metadata":{"integrity":"abc"}}"#,
    "\n",
    r#"{"name":"User","is_user":true,"is_system":false,"mes":"Hello, Ada.","extra":{}}"#,
);

/// The swipes of the chat's last message, and which one it shows.
fn swipes(scene: &Scene) -> (Vec<String>, Option<usize>) {
    let held = scene.file();
    let last = held.len() - 1;
    let message = held.message(last).expect("a message");
    let found = (0..message.swipe_count())
        .map(|index| message.swipe(index).expect("a swipe").to_owned())
        .collect();
    (found, message.shown_swipe())
}

#[test]
fn addswipe_appends_a_swipe_and_answers_its_index() {
    let mut scene = Scene::of("addswipe", SWIPED);

    assert_eq!(scene.pipe("/addswipe Third."), "2");

    let (found, shown) = swipes(&scene);
    assert_eq!(found, ["First.", "Second.", "Third."]);
    assert_eq!(shown, Some(1), "the message goes on showing its own swipe");
    assert_eq!(
        scene.file().message(1).expect("a message").text(),
        "Second."
    );
}

#[test]
fn addswipe_with_switch_shows_the_swipe_it_added() {
    let mut scene = Scene::of("addswipe-switch", SWIPED);

    assert_eq!(scene.pipe("/addswipe switch=true Third."), "2");

    let (_found, shown) = swipes(&scene);
    assert_eq!(shown, Some(2));
    assert_eq!(scene.file().message(1).expect("a message").text(), "Third.");
}

#[test]
fn addswipe_starts_the_swipe_list_of_a_message_that_has_none() {
    let mut scene = Scene::of("addswipe-first", PLAIN);

    assert_eq!(scene.pipe("/addswipe Another."), "1");

    let (found, shown) = swipes(&scene);
    assert_eq!(found, ["Only.", "Another."]);
    assert_eq!(shown, Some(0));
}

#[test]
fn addswipe_with_nothing_to_add_leaves_the_chat_alone() {
    let mut scene = Scene::of("addswipe-empty", SWIPED);

    assert_eq!(scene.pipe("/addswipe"), "");

    let (found, _shown) = swipes(&scene);
    assert_eq!(found, ["First.", "Second."]);
}

#[test]
fn addswipe_on_a_user_message_says_so_and_adds_nothing() {
    let mut scene = Scene::of("addswipe-user", BY_USER);

    let ran = scene.run("/addswipe Another.");

    assert_eq!(ran.said(), ["can't add swipes to user messages"]);
    assert_eq!(ran.pipe.expect("the run goes on"), "");
    assert_eq!(scene.file().message(0).expect("a message").swipe_count(), 0);
}

#[test]
fn addswipe_in_a_chat_with_no_messages_says_so() {
    let mut scene = Scene::of(
        "addswipe-empty-chat",
        r#"{"user_name":"User","character_name":"Ada","chat_metadata":{}}"#,
    );

    let ran = scene.run("/addswipe Another.");

    assert_eq!(ran.said(), ["no messages to add swipes to"]);
    assert_eq!(ran.pipe.expect("the run goes on"), "");
}

#[test]
fn delswipe_takes_the_swipe_a_number_names_counted_from_one() {
    let mut scene = Scene::of("delswipe-one", SWIPED);

    assert_eq!(scene.pipe("/delswipe 1"), "0");

    let (found, shown) = swipes(&scene);
    assert_eq!(found, ["Second."]);
    assert_eq!(shown, Some(0));
}

#[test]
fn delswipe_with_no_number_takes_the_swipe_on_show() {
    let mut scene = Scene::of("delswipe-shown", SWIPED);

    assert_eq!(scene.pipe("/delswipe"), "0");

    let (found, shown) = swipes(&scene);
    assert_eq!(found, ["First."]);
    assert_eq!(shown, Some(0));
    assert_eq!(scene.file().message(1).expect("a message").text(), "First.");
}

#[test]
fn delswipe_refuses_a_number_below_one() {
    let mut scene = Scene::of("delswipe-zero", SWIPED);

    let ran = scene.run("/delswipe 0");

    assert_eq!(ran.said(), ["invalid swipe ID"]);
    assert_eq!(ran.pipe.expect("the run goes on"), "");
    let (found, _shown) = swipes(&scene);
    assert_eq!(found, ["First.", "Second."]);
}

#[test]
fn delswipe_cannot_take_the_last_swipe_of_a_message() {
    let mut scene = Scene::of(
        "delswipe-last",
        concat!(
            r#"{"user_name":"User","character_name":"Ada","chat_metadata":{}}"#,
            "\n",
            r#"{"name":"Ada","is_user":false,"is_system":false,"mes":"Only.","extra":{},"#,
            r#""swipe_id":0,"swipes":["Only."],"swipe_info":[{}]}"#,
        ),
    );

    let failure = scene.failure("/delswipe 1");

    assert!(failure.to_string().contains("no such swipe"), "{failure}");
}

#[test]
fn delswipe_refuses_what_is_no_number() {
    for asked in ["typo", "2nd", "1.5", "-1"] {
        let mut scene = Scene::of("delswipe-typo", SWIPED);

        let ran = scene.run(&format!("/delswipe {asked}"));

        assert_eq!(ran.said(), ["invalid swipe ID"], "{asked}");
        assert_eq!(ran.pipe.expect("the run goes on"), "");
        let (found, _shown) = swipes(&scene);
        assert_eq!(found, ["First.", "Second."], "{asked}");
    }
}
