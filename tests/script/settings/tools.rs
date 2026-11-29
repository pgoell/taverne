use serde_json::Value as Json;

use super::Fixture;

/// The schema the fixture's tool takes, as a script would write it.
const SCHEMA: &str = r#"{"type":"object","properties":{"message":{"type":"string"}}}"#;

/// Registers a tool named `echo` whose closure answers the `message` it was
/// called with.
fn echo(fixture: &Fixture) {
    fixture.run(&format!(
        "/tools-register name=echo description=\"Says a thing.\" parameters={SCHEMA} {{: /pass {{{{var::arg.message}}}} :}}"
    ));
}

#[test]
fn tools_list_answers_the_tool_built_in_as_openai_writes_a_function() {
    let fixture = Fixture::new("tools-list");

    let written = fixture.run("/tools-list");

    let read: Json = serde_json::from_str(&written).expect("the list is JSON");
    let found = read.as_array().expect("an array");
    assert_eq!(found[0]["type"], "function");
    assert_eq!(found[0]["function"]["name"], "roll_dice");
    assert!(found[0]["function"]["parameters"].is_object(), "{written}");
}

#[test]
fn a_registered_tool_joins_the_list_and_leaves_it_again() {
    let fixture = Fixture::new("tools-register");

    echo(&fixture);

    let listed = |written: String| {
        serde_json::from_str::<Json>(&written)
            .expect("JSON")
            .as_array()
            .expect("an array")
            .iter()
            .map(|found| {
                found["function"]["name"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned()
            })
            .collect::<Vec<String>>()
    };
    assert_eq!(listed(fixture.run("/tools-list")), ["roll_dice", "echo"]);

    assert_eq!(fixture.run("/tools-unregister echo"), "");

    assert_eq!(listed(fixture.run("/tools-list")), ["roll_dice"]);
}

#[test]
fn registering_a_name_twice_leaves_the_tool_the_second_call_describes() {
    let fixture = Fixture::new("tools-again");
    echo(&fixture);

    fixture.run(&format!(
        "/tools-register name=echo description=\"Shouts a thing.\" parameters={SCHEMA} {{: /pass loud :}}"
    ));

    let read: Json = serde_json::from_str(&fixture.run("/tools-list")).expect("JSON");
    let found = read.as_array().expect("an array");
    assert_eq!(found.len(), 2, "{read}");
    assert_eq!(found[1]["function"]["description"], "Shouts a thing.");
    assert_eq!(
        fixture.run(r#"/tools-invoke parameters={"message":"hi"} echo"#),
        "loud"
    );
}

#[test]
fn tools_invoke_runs_the_closure_over_the_arguments_it_is_given() {
    let fixture = Fixture::new("tools-invoke");
    echo(&fixture);

    assert_eq!(
        fixture.run(r#"/tools-invoke parameters={"message":"greetings"} echo"#),
        "greetings"
    );
}

/// SillyTavern reads a named argument up to the first space unless it is
/// quoted or a `[list]`, so a schema or an argument with a space in it comes
/// through a variable, which is how its own help writes the example.
#[test]
fn an_argument_with_a_space_in_it_comes_through_a_variable() {
    let fixture = Fixture::new("tools-spaced");
    echo(&fixture);

    assert_eq!(
        fixture.run(
            r#"/let key=asked {"message":"hi there"} | /tools-invoke parameters={{var::asked}} echo"#
        ),
        "hi there"
    );
}

#[test]
fn an_argument_under_an_object_arrives_under_its_own_path() {
    let fixture = Fixture::new("tools-nested");
    fixture.run(
        "/tools-register name=deep description=\"Reads a nested argument.\" parameters={SCHEMA} {: /pass {{var::arg.who.name}} :}"
            .replace("{SCHEMA}", SCHEMA)
            .as_str(),
    );

    assert_eq!(
        fixture.run(r#"/tools-invoke parameters={"who":{"name":"Ada"}} deep"#),
        "Ada"
    );
}

#[test]
fn an_argument_that_is_a_list_arrives_as_the_json_it_was_written_as() {
    let fixture = Fixture::new("tools-list-arg");
    fixture.run(
        "/tools-register name=many description=\"Reads a list.\" parameters={SCHEMA} {: /pass {{var::arg.names}} :}"
            .replace("{SCHEMA}", SCHEMA)
            .as_str(),
    );

    assert_eq!(
        fixture.run(r#"/tools-invoke parameters={"names":["Ada","Bea"]} many"#),
        r#"["Ada","Bea"]"#
    );
}

#[test]
fn tools_invoke_runs_the_tool_built_in_as_a_reply_runs_it() {
    let fixture = Fixture::new("tools-invoke-dice");

    let rolled = fixture.run(r#"/tools-invoke parameters={"formula":"2d6"} roll_dice"#);

    let total: i64 = rolled
        .strip_prefix("2d6: ")
        .unwrap_or_default()
        .parse()
        .unwrap_or_default();
    assert!((2..=12).contains(&total), "{rolled}");
}

#[test]
fn tools_invoke_refuses_a_name_no_tool_carries() {
    let fixture = Fixture::new("tools-invoke-missing");

    let failure = fixture
        .ran("/tools-invoke parameters={} nothing")
        .expect_err("no such tool");

    assert!(
        failure.to_string().contains("no tool is named"),
        "{failure}"
    );
}

#[test]
fn tools_register_refuses_an_unnamed_argument_that_is_not_a_closure() {
    let fixture = Fixture::new("tools-no-closure");

    let failure = fixture
        .ran(&format!(
            "/tools-register name=echo description=\"Says a thing.\" parameters={SCHEMA} plain text"
        ))
        .expect_err("the action must be a closure");

    assert!(failure.to_string().contains("needs a closure"), "{failure}");
}

#[test]
fn tools_register_refuses_a_schema_that_is_not_json() {
    let fixture = Fixture::new("tools-bad-schema");

    let failure = fixture
        .ran("/tools-register name=echo description=\"Says.\" parameters=nope {: /pass :}")
        .expect_err("the schema must be JSON");

    assert!(failure.to_string().contains("not JSON"), "{failure}");
}

#[test]
fn tools_register_refuses_the_two_arguments_taverne_cannot_honour() {
    let fixture = Fixture::new("tools-unsupported");

    let stealth = fixture
        .ran(&format!(
            "/tools-register name=echo description=\"Says.\" parameters={SCHEMA} stealth=on {{: /pass :}}"
        ))
        .expect_err("stealth is turned down");
    let gate = fixture
        .ran(&format!(
            "/tools-register name=echo description=\"Says.\" parameters={SCHEMA} shouldRegister={{: /pass true :}} {{: /pass :}}"
        ))
        .expect_err("shouldRegister is turned down");

    assert!(stealth.to_string().contains("stealth=on"), "{stealth}");
    assert!(gate.to_string().contains("shouldRegister="), "{gate}");
}

#[test]
fn tools_register_refuses_a_call_that_names_no_tool() {
    let fixture = Fixture::new("tools-nameless");

    let failure = fixture
        .ran(&format!(
            "/tools-register description=\"Says.\" parameters={SCHEMA} {{: /pass :}}"
        ))
        .expect_err("name= is needed");

    assert!(failure.to_string().contains("needs name="), "{failure}");
}

/// SillyTavern's `registerFunctionTool` overwrites the entry of that name, so
/// a script's tool stands in for the one taverne builds in, in the list the
/// model is offered as much as in `/tools-invoke`.
#[test]
fn a_registered_tool_stands_in_for_the_one_built_in_of_that_name() {
    let fixture = Fixture::new("tools-over-dice");

    fixture.run(&format!(
        "/tools-register name=roll_dice description=\"Never rolls.\" parameters={SCHEMA} {{: /pass always 7 :}}"
    ));

    let read: Json = serde_json::from_str(&fixture.run("/tools-list")).expect("JSON");
    let found = read.as_array().expect("an array");
    assert_eq!(found.len(), 1, "{read}");
    assert_eq!(found[0]["function"]["description"], "Never rolls.");
    assert_eq!(
        fixture.run(r#"/tools-invoke parameters={"formula":"2d6"} roll_dice"#),
        "always 7"
    );
}
