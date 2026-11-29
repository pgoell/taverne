//! What a group's reply offers the model to call.

use serde_json::{Value, json};
use taverne::store::data_dir::Kind;

use super::reply::Party;
use crate::chats::reply::{MODEL, quick};

#[tokio::test]
async fn a_group_reply_offers_no_tool_a_script_registered() {
    let answers = vec![
        quick(&["Tea?"], 0),
        quick(&["Cake."], 0),
        quick(&["Up."], 0),
    ];
    let (party, revision) = Party::new("group-tools", answers, 5).await;
    let path = party
        .fixture
        .data()
        .file(Kind::OpenAiSettings, &["Default.json"])
        .unwrap();
    let mut preset: Value = serde_json::from_str(&party.fixture.text(&path)).unwrap();
    preset["function_calling"] = json!(true);
    std::fs::write(&path, preset.to_string()).unwrap();
    let registered = party
        .script(
            "Dot",
            concat!(
                r#"/tools-register name=shout description="Says a thing louder.""#,
                r#" parameters={"type":"object"} {: /pass loud :}"#,
            ),
        )
        .await;
    assert_eq!(
        registered.last().expect("an event").0,
        "done",
        "{registered:?}"
    );

    let _events = party
        .reply(json!({"revision": revision, "text": "Hello.", "model": MODEL}))
        .await;

    let offered = party.fake.bodies()[0]["tools"].clone();
    let names: Vec<&str> = offered
        .as_array()
        .expect("the request offers tools")
        .iter()
        .map(|tool| tool["function"]["name"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(names, ["roll_dice"]);
}
