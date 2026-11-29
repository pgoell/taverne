//! A group's replies, asked of a fake model server.

use axum::Router;
use axum::http::StatusCode;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use taverne::api::app::document;
use taverne::format::card::Card;
use taverne::format::chat::Chat;
use taverne::store::characters::Characters;
use taverne::store::chats::{Activation, Chats, Folder, Groups, NewGroup};
use taverne::store::data_dir::Kind;
use taverne::store::index::vectors::Vectors;
use tower::ServiceExt;

use crate::chats::reply::fake::{Answer, Fake};
use crate::chats::reply::vectors::{Embedder, MODEL as EMBED, SPACE};
use crate::chats::reply::{MODEL, events, posted, quick, slow, streamed};
use crate::chats::{route, start};
use crate::{Fixture, ask};

pub(super) const CHAT: &str = "Tea time";

/// A group of three who all answer in list order, on a chat that opens with
/// the user's greeting, and an app that asks `fake` for replies.
pub(super) struct Party {
    pub(super) fixture: Fixture,
    pub(super) fake: Fake,
    app: Router,
    group: String,
}

impl Party {
    pub(super) async fn new(label: &str, answers: Vec<Answer>, delay: u64) -> (Self, String) {
        let fixture = Fixture::new(label);
        let characters = Characters::new(fixture.data());
        for (name, description) in [
            ("Dot", "Dot counts."),
            ("Bob", "Bob bakes."),
            ("Cleo", "Cleo climbs."),
        ] {
            let card = Card {
                name: name.to_owned(),
                description: description.to_owned(),
                ..Card::default()
            };
            characters.create(&card, None).expect("the card is written");
        }
        let group = Groups::new(fixture.data())
            .create(
                NewGroup {
                    name: Some("Tea".to_owned()),
                    members: vec!["Dot.png".into(), "Bob.png".into(), "Cleo.png".into()],
                    activation: Activation::List,
                    chat_id: Some(CHAT.to_owned()),
                    chats: Some(vec![CHAT.to_owned()]),
                    auto_mode_delay: delay,
                    ..NewGroup::default()
                },
                taverne::format::chat::Timestamp::from_unix_millis(1_767_603_787_042),
            )
            .expect("the group is made");
        let path = fixture
            .data()
            .file(Kind::GroupChats, &[&format!("{CHAT}.jsonl")])
            .expect("a chat path");
        let header = json!({"user_name": "User", "character_name": "unused", "chat_metadata": {}});
        fixture
            .data()
            .write(&path, &mut header.to_string().as_bytes())
            .expect("the chat is written");
        let revision = Chats::new(fixture.data())
            .open(Folder::Group, CHAT)
            .expect("the chat opens")
            .revision
            .to_string();
        let fake = Fake::start(answers).await;
        let app = fixture.app_asking(&fake.base);
        let (status, _) = ask(
            app.clone(),
            "PUT",
            "/api/keys/openrouter",
            Some(json!({"key": "sk-or-v1-test"})),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        (
            Self {
                fixture,
                fake,
                app,
                group: group.id().to_owned(),
            },
            revision,
        )
    }

    fn path(&self, rest: &str) -> String {
        format!(
            "/api/groups/{}/chats/{}/reply{rest}",
            self.group,
            CHAT.replace(' ', "%20")
        )
    }

    pub(super) fn file(&self) -> Chat {
        Chats::new(self.fixture.data())
            .read(Folder::Group, CHAT)
            .expect("the chat")
    }

    fn said(&self) -> Vec<(String, String)> {
        self.file()
            .messages()
            .map(|message| {
                (
                    message.speaker().name().to_string(),
                    message.text().to_owned(),
                )
            })
            .collect()
    }

    /// Runs `script` in a chat of its own with `card`, on the same server the
    /// group's replies go to, so that what the run kept in memory, such as a
    /// tool it registered, the next reply sees. A script runs in a
    /// character's chat alone, which is why it cannot run in the group's.
    pub(super) async fn script(&self, card: &str, script: &str) -> Vec<(String, Value)> {
        let (chat, _revision) = start(&self.fixture, card, json!({})).await;
        let answer = self
            .app
            .clone()
            .oneshot(posted(
                &route(card, &chat, "/script"),
                &json!({"script": script}),
            ))
            .await
            .unwrap();
        assert_eq!(answer.status(), StatusCode::OK);
        let bytes = answer.into_body().collect().await.unwrap().to_bytes();
        events(std::str::from_utf8(&bytes).unwrap())
    }

    pub(super) async fn reply(&self, sent: Value) -> Vec<(String, Value)> {
        let answer = self
            .app
            .clone()
            .oneshot(posted(&self.path(""), &sent))
            .await
            .unwrap();
        assert_eq!(answer.status(), StatusCode::OK);
        let bytes = answer.into_body().collect().await.unwrap().to_bytes();
        events(std::str::from_utf8(&bytes).unwrap())
    }

    /// Asks for a reply, reads its stream until `enough` holds for what was
    /// read, stops it, and answers every event the stream carried.
    async fn stopped(&self, sent: Value, enough: impl Fn(&str) -> bool) -> Vec<(String, Value)> {
        let answer = self
            .app
            .clone()
            .oneshot(posted(&self.path(""), &sent))
            .await
            .unwrap();
        let mut body = answer.into_body();
        let mut read = String::new();
        while !enough(&read) {
            let frame = body.frame().await.unwrap().unwrap();
            if let Some(data) = frame.data_ref() {
                read.push_str(std::str::from_utf8(data).unwrap());
            }
        }
        let (status, _) = ask(self.app.clone(), "DELETE", &self.path(""), None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let rest = body.collect().await.unwrap().to_bytes();
        read.push_str(std::str::from_utf8(&rest).unwrap());
        events(&read)
    }
}

fn named<'a>(events: &'a [(String, Value)], name: &str) -> Vec<&'a Value> {
    events
        .iter()
        .filter(|(found, _)| found == name)
        .map(|(_, data)| data)
        .collect()
}

pub(super) fn contents(body: &Value) -> Vec<String> {
    body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|message| message["content"].as_str().unwrap().to_owned())
        .collect()
}

/// The event names the API document gives the group reply stream.
fn documented_events() -> Vec<String> {
    let api: Value = serde_json::from_str(document()).unwrap();
    let schemas = &api["components"]["schemas"];
    let stream = &api["paths"]["/api/groups/{group}/chats/{chat}/reply"]["post"]["responses"]["200"]
        ["content"]["text/event-stream"]["schema"]["$ref"];
    assert_eq!(stream, "#/components/schemas/reply.GroupStreamed");
    let mut names = Vec::new();
    for half in schemas["reply.GroupStreamed"]["oneOf"].as_array().unwrap() {
        let name = half["$ref"].as_str().unwrap().rsplit('/').next().unwrap();
        for event in schemas[name]["oneOf"].as_array().unwrap() {
            let tag = &event["allOf"][1]["properties"]["type"]["enum"][0];
            names.push(tag.as_str().unwrap().to_owned());
        }
    }
    names
}

#[tokio::test]
async fn three_members_answer_in_turn_with_the_group_prompt() {
    let answers = vec![
        quick(&["One."], 0),
        quick(&["Two."], 0),
        quick(&["Three."], 0),
    ];
    let (party, revision) = Party::new("group-round", answers, 5).await;

    let events = party
        .reply(json!({"revision": revision, "text": "Hello, all.", "model": MODEL}))
        .await;

    let order: Vec<&str> = events.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(order[0], "saved");
    let documented = documented_events();
    for (name, data) in &events {
        assert_eq!(data["type"], name.as_str(), "{data}");
        assert!(
            documented.contains(name),
            "the document has no {name} event"
        );
    }
    let speakers: Vec<&str> = named(&events, "speaker")
        .iter()
        .map(|data| data["member"].as_str().unwrap())
        .collect();
    assert_eq!(speakers, ["Dot.png", "Bob.png", "Cleo.png"]);
    assert_eq!(named(&events, "done").len(), 3);
    let round = named(&events, "round");
    assert_eq!(round.len(), 1);
    assert_eq!(
        round[0]["members"],
        json!(["Dot.png", "Bob.png", "Cleo.png"])
    );
    assert_eq!(order.last(), Some(&"round"));
    assert_eq!(
        party.said(),
        [
            ("Ada Lovelace".to_owned(), "Hello, all.".to_owned()),
            ("Dot".to_owned(), "One.".to_owned()),
            ("Bob".to_owned(), "Two.".to_owned()),
            ("Cleo".to_owned(), "Three.".to_owned()),
        ]
    );
    let chat = party.file();
    let rounds: Vec<Value> = (1..4)
        .map(|index| {
            let message = chat.message(index).unwrap();
            assert_eq!(
                message.avatar(),
                Some(["Dot.png", "Bob.png", "Cleo.png"][index - 1])
            );
            assert!(message.forces_avatar());
            message.extra().unwrap()["gen_id"].clone()
        })
        .collect();
    assert!(rounds.iter().all(|round| *round == rounds[0]));

    let bodies = party.fake.bodies();
    assert_eq!(bodies.len(), 3);
    let bob = contents(&bodies[1]);
    assert_eq!(
        bob.last().unwrap(),
        "[Write the next reply only as Bob.]",
        "the group nudge closes the history"
    );
    assert!(bob.contains(&"Dot: One.".to_owned()), "{bob:?}");
    assert!(
        bob.contains(&"[Start a new group chat. Group members: Dot, Bob, Cleo]".to_owned()),
        "{bob:?}"
    );
    assert!(
        bob.iter().any(|text| text.contains("Bob bakes.")),
        "{bob:?}"
    );
    assert!(
        !bob.iter().any(|text| text.contains("Dot counts.")),
        "swap mode sends the speaker's card alone"
    );
}

#[tokio::test]
async fn a_member_keeps_no_name_of_their_own_and_no_other_members_line() {
    let answers = vec![
        quick(&["Dot: One.\nDot: Two."], 0),
        quick(&["Bob: Three.\nCleo: Four."], 0),
        quick(&["Five."], 0),
    ];
    let (party, revision) = Party::new("group-names", answers, 5).await;

    party
        .reply(json!({"revision": revision, "text": "Hello, all.", "model": MODEL}))
        .await;

    assert_eq!(
        party.said()[1..],
        [
            ("Dot".to_owned(), "One.\nTwo.".to_owned()),
            ("Bob".to_owned(), "Three.".to_owned()),
            ("Cleo".to_owned(), "Five.".to_owned()),
        ]
    );
}

#[tokio::test]
async fn a_stop_in_the_middle_of_the_round_ends_it_there() {
    let answers = vec![quick(&["One."], 0), slow(), quick(&["Three."], 0)];
    let (party, revision) = Party::new("group-stop", answers, 5).await;

    let events = party
        .stopped(
            json!({"revision": revision, "text": "Hello, all.", "model": MODEL}),
            |read| {
                read.split("event: speaker")
                    .nth(2)
                    .is_some_and(|second| second.contains("event: text"))
            },
        )
        .await;

    let speakers = named(&events, "speaker");
    assert_eq!(speakers.len(), 2, "the third member never speaks");
    let done = named(&events, "done");
    assert_eq!(done.len(), 2);
    assert_eq!(done[0]["finish"], "stop");
    assert_eq!(done[1]["finish"], "stopped");
    assert!(named(&events, "round").is_empty());
    let said = party.said();
    assert_eq!(said.len(), 3);
    assert_eq!(said[1], ("Dot".to_owned(), "One.".to_owned()));
    assert_eq!(said[2].0, "Bob");
    assert!(said[2].1.starts_with("w0"), "{said:?}");
    assert_eq!(party.fake.bodies().len(), 2);
    let (status, _) = ask(party.app.clone(), "DELETE", &party.path(""), None).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "nothing is under way any more"
    );
}

#[tokio::test]
async fn regenerating_takes_the_last_round_off_and_asks_again() {
    let answers = vec![
        quick(&["One."], 0),
        quick(&["Two."], 0),
        quick(&["Three."], 0),
        quick(&["Uno."], 0),
        quick(&["Dos."], 0),
        quick(&["Tres."], 0),
    ];
    let (party, revision) = Party::new("group-regenerate", answers, 5).await;
    let first = party
        .reply(json!({"revision": revision, "text": "Hello, all.", "model": MODEL}))
        .await;
    let revision = named(&first, "round")[0]["revision"].clone();

    let again = party
        .reply(json!({"revision": revision, "kind": "regenerate", "model": MODEL}))
        .await;

    assert_eq!(named(&again, "speaker").len(), 3);
    let texts: Vec<String> = party.said().into_iter().map(|(_, text)| text).collect();
    assert_eq!(texts, ["Hello, all.", "Uno.", "Dos.", "Tres."]);
}

#[tokio::test]
async fn auto_mode_keeps_the_rounds_going_until_stopped() {
    let answers: Vec<Answer> = (0..30)
        .map(|turn| quick(&[&format!("Line {turn}.")], 0))
        .collect();
    let (party, revision) = Party::new("group-auto", answers, 0).await;

    let events = party
        .stopped(
            json!({"revision": revision, "text": "Go on.", "model": MODEL, "auto": true}),
            |read| read.matches("event: round").count() >= 2,
        )
        .await;

    assert!(named(&events, "round").len() >= 2, "{events:?}");
    let said = party.said();
    assert_eq!(said[0].1, "Go on.");
    assert!(said.len() >= 7, "two rounds of three answered: {said:?}");
    assert!(streamed(&events).starts_with("Line 0."));
}

#[tokio::test]
async fn a_regenerate_that_cannot_be_built_answers_400_and_keeps_the_round() {
    let answers = vec![
        quick(&["One."], 0),
        quick(&["Two."], 0),
        quick(&["Three."], 0),
    ];
    let (party, revision) = Party::new("group-regenerate-unbuilt", answers, 5).await;
    let first = party
        .reply(json!({"revision": revision, "text": "Hello, all.", "model": MODEL}))
        .await;
    let revision = named(&first, "round")[0]["revision"].clone();
    let mut settings = party.fixture.settings();
    settings["oai_settings"]
        .as_object_mut()
        .unwrap()
        .remove("preset_settings_openai");
    let path = party.fixture.data().settings();
    party
        .fixture
        .data()
        .write(&path, &mut settings.to_string().as_bytes())
        .expect("the settings are written");

    let (status, _) = ask(
        party.app.clone(),
        "POST",
        &party.path(""),
        Some(json!({"revision": revision, "kind": "regenerate", "model": MODEL})),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    let texts: Vec<String> = party.said().into_iter().map(|(_, text)| text).collect();
    assert_eq!(texts, ["Hello, all.", "One.", "Two.", "Three."]);
    assert_eq!(party.fake.bodies().len(), 3);
}

#[tokio::test]
async fn the_prompt_of_a_regenerate_leaves_the_whole_last_round_out() {
    let answers = vec![
        quick(&["One."], 0),
        quick(&["Two."], 0),
        quick(&["Three."], 0),
    ];
    let (party, revision) = Party::new("group-regenerate-prompt", answers, 5).await;
    let first = party
        .reply(json!({"revision": revision, "text": "Hello, all.", "model": MODEL}))
        .await;
    let revision = named(&first, "round")[0]["revision"].clone();

    let (status, body) = ask(
        party.app.clone(),
        "POST",
        &party.path("/prompt"),
        Some(json!({"revision": revision, "kind": "regenerate", "model": MODEL})),
    )
    .await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["member"], "Dot.png");
    let shown = contents(&body);
    assert!(
        !shown
            .iter()
            .any(|text| text.contains("One.") || text.contains("Two.")),
        "{shown:?}"
    );
    assert_eq!(party.said().len(), 4, "the preview changes nothing");
}

/// A group chat of two messages with vector chat memory switched on, and an
/// app that asks `embedder` for embeddings and for replies, which it has no
/// route for.
async fn remembering(label: &str) -> (Party, String, Embedder, Router) {
    let (party, revision) = Party::new(label, Vec::new(), 5).await;
    let mut settings = party.fixture.settings();
    settings["extension_settings"]["vectors"] = json!({
        "source": "openrouter",
        "openrouter_model": EMBED,
        "query": 1,
        "enabled_chats": true,
        "position": 1,
        "depth": 2,
        "protect": 0,
        "insert": 3,
    });
    let data = party.fixture.data();
    data.write(&data.settings(), &mut settings.to_string().as_bytes())
        .expect("the settings are written");
    let path = data
        .file(Kind::GroupChats, &[&format!("{CHAT}.jsonl")])
        .expect("a chat path");
    let lines = [
        json!({"user_name": "User", "character_name": "unused", "chat_metadata": {}}),
        json!({"name": "User", "is_user": true, "mes": "The garden needs rain."}),
        json!({"name": "Dot", "is_user": false, "mes": "The storm will bring it."}),
    ];
    let text: Vec<String> = lines.iter().map(ToString::to_string).collect();
    data.write(&path, &mut text.join("\n").as_bytes())
        .expect("the chat is written");
    let revision = Chats::new(data)
        .open(Folder::Group, CHAT)
        .map_or(revision, |opened| opened.revision.to_string());
    let embedder = Embedder::start().await;
    let app = party.fixture.app_asking(&embedder.base);
    let (status, _) = ask(
        app.clone(),
        "PUT",
        "/api/keys/openrouter",
        Some(json!({"key": "sk-or-v1-test"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    (party, revision, embedder, app)
}

#[tokio::test]
async fn a_group_chat_keeps_one_vector_collection_whoever_speaks() {
    let (party, revision, _embedder, app) = remembering("group-vectors").await;

    for member in ["Bob.png", "Cleo.png"] {
        let (status, body) = ask(
            app.clone(),
            "POST",
            &party.path("/prompt"),
            Some(json!({"revision": revision, "model": MODEL, "member": member})),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    let store = Vectors::new(&party.fixture.data());
    let count = |collection: &str| store.hashes(SPACE, collection).unwrap().len();
    assert_eq!(count(&format!("chat:/{CHAT}")), 2);
    assert_eq!(count(&format!("chat:Bob/{CHAT}")), 0);
    assert_eq!(count(&format!("chat:Cleo/{CHAT}")), 0);
}

/// The user's new message is embedded twice in a turn: once as the chat's
/// newest message and once as the query. A second build of the same turn
/// would ask for the query a third time.
#[tokio::test]
async fn a_group_reply_embeds_its_query_once() {
    let (party, revision, embedder, app) = remembering("group-vectors-once").await;
    let query = "Will it rain on the garden?";

    let answer = app
        .oneshot(posted(
            &party.path(""),
            &json!({"revision": revision, "text": query, "model": MODEL}),
        ))
        .await
        .unwrap();
    assert_eq!(answer.status(), StatusCode::OK);
    let bytes = answer.into_body().collect().await.unwrap().to_bytes();
    let events = events(std::str::from_utf8(&bytes).unwrap());

    assert_eq!(named(&events, "speaker").len(), 1, "{events:?}");
    assert_eq!(named(&events, "done")[0]["finish"], "failed", "{events:?}");
    let embedded = embedder.taken();
    let asked = embedded.iter().filter(|text| text.contains(query)).count();
    assert_eq!(asked, 2, "{embedded:?}");
}
