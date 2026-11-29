//! A group chat's greeting that its file still holds with macros.

use serde_json::json;
use taverne::store::chats::{Chats, Folder};
use taverne::store::data_dir::Kind;

use super::reply::{CHAT, Party, contents};
use crate::chats::reply::{MODEL, quick};

#[tokio::test]
async fn a_raw_greeting_is_filled_for_the_member_who_sent_it_not_the_one_who_speaks() {
    let answers = vec![
        quick(&["One."], 0),
        quick(&["Two."], 0),
        quick(&["Three."], 0),
    ];
    let (party, _) = Party::new("group-raw-greeting", answers, 5).await;
    let path = party
        .fixture
        .data()
        .file(Kind::GroupChats, &[&format!("{CHAT}.jsonl")])
        .unwrap();
    let lines = [
        json!({"user_name": "User", "character_name": "unused", "chat_metadata": {}}),
        json!({"name": "Bob", "is_user": false, "is_system": false, "mes": "I am {{char}} of {{group}}.", "original_avatar": "Bob.png", "extra": {}}),
    ];
    let text = lines.map(|line| line.to_string()).join("\n");
    party
        .fixture
        .data()
        .write(&path, &mut text.as_bytes())
        .unwrap();
    let revision = Chats::new(party.fixture.data())
        .open(Folder::Group, CHAT)
        .unwrap()
        .revision
        .to_string();

    let _events = party
        .reply(json!({"revision": revision, "text": "Hello, all.", "model": MODEL}))
        .await;

    let first = contents(&party.fake.bodies()[0]);
    assert!(
        first
            .iter()
            .any(|content| content.ends_with("I am Bob of Dot, Bob, Cleo.")),
        "Dot's prompt did not hold Bob's greeting as Bob's: {first:?}"
    );
    assert_eq!(
        party.file().message(0).unwrap().text(),
        "I am Bob of Dot, Bob, Cleo."
    );
}
