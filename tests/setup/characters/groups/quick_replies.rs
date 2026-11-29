//! The quick replies a group's reply runs on its own.

use serde_json::json;
use taverne::format::card::Card;
use taverne::store::characters::Characters;
use taverne::store::data_dir::Kind;

use super::reply::{Party, contents};
use crate::chats::reply::{MODEL, quick};
use crate::named;

#[tokio::test]
async fn what_a_before_generation_reply_writes_is_in_the_first_members_prompt() {
    let answers = vec![
        quick(&["One."], 0),
        quick(&["Two."], 0),
        quick(&["Three."], 0),
    ];
    let (party, revision) = Party::new("group-qr-before", answers, 5).await;
    let data = party.fixture.data();
    Characters::new(data.clone())
        .edit(
            "Dot",
            &Card {
                name: "Dot".to_owned(),
                description: "Dot feels {{getvar::mood}}.".to_owned(),
                ..Card::default()
            },
        )
        .expect("the card is edited");
    let set = json!({
        "version": 2,
        "name": "Auto",
        "disableSend": false,
        "qrList": [{
            "id": 1,
            "label": "Mood",
            "title": "",
            "message": "/setvar key=mood happy",
            "contextList": [],
            "preventAutoExecute": false,
            "isHidden": false,
            "executeBeforeGeneration": true,
        }],
        "idIndex": 2,
    });
    data.write(
        &named(&data, Kind::QuickReplies, "Auto.json"),
        &mut set.to_string().as_bytes(),
    )
    .expect("the set is written");
    let mut settings = party.fixture.settings();
    settings["extension_settings"]["quickReplyV2"] = json!({
        "isEnabled": true,
        "config": {"setList": [{"set": "Auto", "isVisible": true}]},
    });
    data.write(&data.settings(), &mut settings.to_string().as_bytes())
        .expect("the settings are written");

    let events = party
        .reply(json!({"revision": revision, "text": "Hello, all.", "model": MODEL}))
        .await;

    let errors: Vec<_> = events
        .iter()
        .filter(|(name, data)| name == "done" && !data["error"].is_null())
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
    let bodies = party.fake.bodies();
    let dot = contents(&bodies[0]);
    assert!(
        dot.iter().any(|text| text.contains("Dot feels happy.")),
        "{dot:?}"
    );
}
