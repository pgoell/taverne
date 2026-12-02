//! The text completion prompts, stop strings and cleaned replies of a group
//! chat, recorded from SillyTavern 1.19.0 by `golden/record.mjs`: SillyTavern's
//! own server and page built each one for a forced speaker against a fake
//! backend that wrote down the request. A golden that no longer matches says
//! taverne builds a group's prompt differently from `Generate`.

use std::path::Path;

use serde_json::Value;
use taverne::format::card::Card;
use taverne::format::chat::Chat;
use taverne::prompt::build::context::Inputs as Shared;
use taverne::prompt::build::context::Kind;
use taverne::prompt::build::group::party::{Member, Party};
use taverne::prompt::build::text_completion::build::{Inputs, build};
use taverne::prompt::build::text_completion::options::Options;
use taverne::prompt::build::text_completion::reply::clean;
use taverne::prompt::injection::note::Note;
use taverne::prompt::macros::context::Clock;
use taverne::prompt::macros::context::variables::Variables;
use taverne::store::chats::Group;
use taverne::store::settings::file::Settings;
use taverne::store::settings::personas;

use crate::text_completion::guesstimate;

/// The members `golden/cast` holds a card for, which every fixture's group
/// lists.
pub(super) const CAST: [&str; 3] = ["Bob", "Cleo", "Dan"];

pub(super) fn read(path: &str) -> String {
    let at = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/prompt/build/group")
        .join(path);
    std::fs::read_to_string(&at).unwrap_or_else(|why| panic!("{}: {why}", at.display()))
}

pub(super) fn json(path: &str) -> Value {
    serde_json::from_str(&read(path)).unwrap()
}

/// `patch` over `base`, as the recorder's own `merge` writes a case's settings
/// over the fixture's: an object is written key by key, anything else is
/// replaced.
pub(super) fn merge(base: &mut Value, patch: &Value) {
    let (Value::Object(base), Value::Object(patch)) = (base, patch) else {
        return;
    };
    for (key, value) in patch {
        match base.get_mut(key) {
            Some(found) if found.is_object() && value.is_object() => merge(found, value),
            _ => {
                base.insert(key.clone(), value.clone());
            }
        }
    }
}

struct Outcome {
    prompt: String,
    stops: Vec<String>,
    reply: String,
}

fn run(fixture: &str, case: &str, tweak: impl FnOnce(&mut Options)) -> Outcome {
    let at = |file: &str| format!("golden/{fixture}/{file}");
    let patch = json(&at("patch.json"));
    let one = patch["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["name"] == case)
        .unwrap();
    let mut fields = json(&at("settings.json"));
    merge(&mut fields, &one["settings"]);
    let settings = Settings::parse(&fields.to_string()).unwrap();
    let mut options = Options::read(&settings).unwrap();
    tweak(&mut options);

    let group = Group::from_fields(patch["group"].as_object().unwrap().clone()).unwrap();
    let cards: Vec<(String, Card)> = CAST
        .iter()
        .map(|name| {
            (
                format!("{name}.png"),
                Card::from_value(&json(&format!("golden/cast/{name}.json"))),
            )
        })
        .collect();
    let members: Vec<Member<'_>> = group
        .members()
        .into_iter()
        .filter_map(|avatar| {
            cards
                .iter()
                .find(|(file, _)| file == avatar)
                .map(|(file, card)| Member {
                    avatar: file.as_str(),
                    card,
                })
        })
        .collect();
    let speaker = format!("{}.png", one["speaker"].as_str().unwrap());
    let party = Party {
        group: &group,
        members: &members,
        speaker: &speaker,
    };
    let card = members
        .iter()
        .find(|member| member.avatar == speaker)
        .unwrap()
        .card;

    let chat = Chat::parse(&read("golden/cast/chat.jsonl"));
    let metadata = chat.header().and_then(|header| header.metadata());
    let persona = personas::active(&settings);
    let note = Note::read(metadata, &settings);
    let mut variables = Variables::default();
    let shared = Shared {
        card: Some(card),
        persona: persona.as_ref(),
        chat: Some(&chat),
        chat_id: group.chat_id(),
        clock: Clock::default(),
        random_seed: 0,
        model: "fake-model",
        input: "",
    }
    .context();
    let context = party.context(shared, metadata, &mut variables);
    let depth_prompts = party.depth_prompts(&context, &mut variables);
    let names = party.names();

    let inputs = Inputs {
        summary: None,
        card,
        persona: persona.as_ref(),
        chat: &chat,
        world_info: None,
        note: &note,
        chara_note: None,
        group: Some(&names),
        member_depth_prompts: &depth_prompts,
        kind: Kind::Normal,
    };
    let prompt = build(&inputs, &options, &context, &mut variables, &guesstimate).unwrap();
    let reply = clean(
        one["reply"].as_str().unwrap(),
        &options,
        &context,
        &mut variables,
        Kind::Normal,
        &prompt.stops,
        Some(&names),
    );
    Outcome {
        prompt: prompt.text,
        stops: prompt.stops,
        reply,
    }
}

fn check(fixture: &str, case: &str) -> Outcome {
    let got = run(fixture, case, |_| {});
    let at = |file: &str| format!("golden/{fixture}/{case}{file}");
    assert_eq!(got.prompt, read(&at(".prompt.txt")), "{fixture}: prompt");
    let stops: Vec<String> = serde_json::from_value(json(&at(".stops.json"))).unwrap();
    assert_eq!(got.stops, stops, "{fixture}: stop strings");
    assert_eq!(
        got.reply,
        read(&at(".reply.txt")),
        "{fixture}: cleaned reply"
    );
    got
}

#[test]
fn a_group_that_swaps_cards_matches_sillytavern() {
    let got = check("swap", "tc");
    assert!(got.stops.contains(&"\nCleo:".to_owned()));
    assert!(got.stops.contains(&"\nDan:".to_owned()));
    assert!(
        !got.reply.contains("Cleo:"),
        "the reply stops where another member speaks: {:?}",
        got.reply
    );
}

#[test]
fn a_group_that_joins_its_cards_matches_sillytavern() {
    let got = check("append", "tc");
    assert!(got.prompt.contains("### Bob's Description"));
    assert!(
        !got.prompt.contains("### Cleo's Description"),
        "a muted member is left out of the join"
    );
}

#[test]
fn a_group_that_joins_muted_cards_matches_sillytavern() {
    let got = check("append-disabled", "tc");
    assert!(got.prompt.contains("### Cleo's Description"));
}

#[test]
fn a_group_reply_keeps_another_members_line_when_trimming_is_off() {
    let got = run("swap", "tc", |options| {
        options.disable_group_trimming = true
    });
    assert!(
        got.reply
            .ends_with("\nCleo: Do not open it over my charts.\nDan: Let him read it."),
        "{:?}",
        got.reply
    );
}
