//! Running a quick reply from a script: `/qr`, `/run` and `/import`.

use serde_json::json;

use crate::{Scene, wrote};

fn with_greet(label: &str) -> Scene {
    let scene = Scene::new(label);
    scene.holding(
        "Auto",
        "Greet",
        "/setvar key=greeted {{arg::who}} | /pass done",
        json!({}),
    );
    scene.global(&["Auto"]);
    scene
}

#[test]
fn qr_runs_the_reply_at_a_number() {
    let scene = with_greet("qr-number");

    assert_eq!(scene.pipe("/qr 0"), "done");
}

#[test]
fn qr_runs_the_reply_of_a_label() {
    let scene = with_greet("qr-label");

    assert_eq!(scene.pipe("/qr Greet"), "done");
}

#[test]
fn qr_runs_a_set_and_label_no_list_holds() {
    let scene = Scene::new("qr-set-label");
    scene.holding("Aside", "Greet", "/pass done", json!({}));

    assert_eq!(scene.pipe("/qr Aside.Greet"), "done");
}

#[test]
fn qr_hands_its_named_arguments_to_the_script_as_arg_macros() {
    let scene = with_greet("qr-args");

    scene.pipe("/qr who=Ada Greet");

    assert_eq!(wrote(&scene, "greeted"), Some(json!("Ada")));
}

#[test]
fn an_argument_the_call_left_out_reads_empty() {
    let scene = with_greet("qr-arg-missing");

    scene.pipe("/qr Greet");

    assert_eq!(wrote(&scene, "greeted"), Some(json!("")));
}

#[test]
fn qr_answers_nothing_for_a_reply_it_cannot_find() {
    let scene = with_greet("qr-missing");

    assert_eq!(scene.pipe("/qr Nowhere"), "");
}

#[test]
fn qr_refuses_a_call_that_names_no_reply() {
    let scene = with_greet("qr-nothing");

    assert!(
        scene
            .failure("/qr")
            .to_string()
            .contains("needs the number or the label")
    );
}

#[test]
fn qr_refuses_a_reply_whose_message_the_client_would_have_to_send() {
    let scene = Scene::new("qr-no-script");
    scene.holding("Auto", "Chat", "just text", json!({}));
    scene.global(&["Auto"]);

    assert!(
        scene
            .failure("/qr Chat")
            .to_string()
            .contains("rather than a script")
    );
}

#[test]
fn run_takes_the_quick_reply_of_a_name_no_scope_holds() {
    let scene = with_greet("run-fall-through");

    assert_eq!(scene.pipe("/run Greet"), "done");
}

#[test]
fn run_hands_its_named_arguments_to_that_quick_reply() {
    let scene = with_greet("run-args");

    scene.pipe("/run who=Zoe Greet");

    assert_eq!(wrote(&scene, "greeted"), Some(json!("Zoe")));
}

#[test]
fn run_reports_the_quick_reply_it_cannot_find() {
    let scene = with_greet("run-missing");

    let failure = scene.failure("/run Nowhere").to_string();

    assert!(
        failure.contains("Error running Quick Reply \"Nowhere\""),
        "{failure}"
    );
}

#[test]
fn import_takes_a_closure_another_reply_holds() {
    let scene = Scene::new("import");
    scene.holding(
        "Library",
        "Helpers",
        "/let twice {: /pass twice over :} |",
        json!({}),
    );

    let pipe = scene.pipe("/import from=Library.Helpers twice | /run twice");

    assert_eq!(pipe, "twice over");
}

#[test]
fn import_takes_a_closure_under_another_name() {
    let scene = Scene::new("import-as");
    scene.holding(
        "Library",
        "Helpers",
        "/let twice {: /pass twice over :} |",
        json!({}),
    );

    let pipe = scene.pipe("/import from=Library.Helpers twice as again | /run again");

    assert_eq!(pipe, "twice over");
}

#[test]
fn import_refuses_a_name_the_other_reply_holds_no_closure_for() {
    let scene = Scene::new("import-missing");
    scene.holding(
        "Library",
        "Helpers",
        "/let twice {: /pass over :} |",
        json!({}),
    );

    let failure = scene
        .failure("/import from=Library.Helpers thrice")
        .to_string();

    assert!(
        failure.contains("No scoped closure named \"thrice\""),
        "{failure}"
    );
}

#[test]
fn import_refuses_a_call_with_no_from() {
    let scene = Scene::new("import-no-from");

    assert!(
        scene
            .failure("/import twice")
            .to_string()
            .contains("requires from=")
    );
}
