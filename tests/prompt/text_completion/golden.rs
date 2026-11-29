//! Prompts, stop strings and cleaned replies recorded from SillyTavern 1.19.0
//! by `golden/record.mjs`: SillyTavern's own server and page ran each case
//! against a fake backend that wrote down the request. A golden that no longer
//! matches says taverne builds the prompt differently from `Generate`.

use serde_json::Value;
use taverne::prompt::build::context::Kind;
use taverne::prompt::build::text_completion::build::{Inputs, Source, build};
use taverne::prompt::build::text_completion::reply::clean;
use taverne::prompt::macros::context::variables::Variables;
use taverne::prompt::tokens::TokenCounter;
use taverne::prompt::world_info::activation::{self, Scan, activate};
use taverne::prompt::world_info::book::{Book, Group};

use super::{Fixture, context, guesstimate, json, read};

struct Outcome {
    prompt: String,
    stops: Vec<String>,
    reply: String,
    sources: Vec<Source>,
}

fn run(fixture: &str, case: &str) -> Outcome {
    let Fixture {
        options,
        card,
        chat,
        persona,
        note,
        patch,
        ..
    } = Fixture::read(fixture);
    let at = |file: &str| format!("golden/{fixture}/{file}");
    let context = context(&card, persona.as_ref(), &chat);
    let mut variables = Variables::default();
    let world_info = patch["world"].as_str().map(|name| {
        let book = Book::read(name, Group::Global, &json(&at("world.json")));
        let wi = &patch["settings"]["world_info_settings"];
        let wanted = activation::Settings {
            scan_depth: wi["world_info_depth"].as_u64().unwrap() as usize,
            include_names: wi["world_info_include_names"].as_bool().unwrap(),
            budget_percent: wi["world_info_budget"].as_u64().unwrap() as usize,
            max_context: options.budget(),
            ..activation::Settings::default()
        };
        let mut header = Value::Null;
        let mut scan = Scan::new(&mut header);
        activate(
            &[book],
            &context,
            &mut variables,
            &wanted,
            &TokenCounter::new(),
            &mut scan,
        )
    });
    let one = patch["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["name"] == case)
        .unwrap();
    let kind = match one["type"].as_str().unwrap() {
        "continue" => Kind::Continue,
        "impersonate" => Kind::Impersonate,
        _ => Kind::Normal,
    };
    let inputs = Inputs {
        summary: None,
        card: &card,
        persona: persona.as_ref(),
        chat: &chat,
        world_info: world_info.as_ref(),
        note: &note,
        chara_note: None,
        group: None,
        member_depth_prompts: &[],
        kind,
    };
    let prompt = build(&inputs, &options, &context, &mut variables, &guesstimate).unwrap();
    let mut reply = one["reply"].as_str().unwrap().to_owned();
    if kind == Kind::Continue {
        let last = chat.messages().last().unwrap().text().to_owned();
        reply = format!("{last}{reply}");
    }
    let reply = clean(
        &reply,
        &options,
        &context,
        &mut variables,
        kind,
        &prompt.stops,
        None,
    );
    Outcome {
        sources: prompt.parts.iter().map(|part| part.source).collect(),
        prompt: prompt.text,
        stops: prompt.stops,
        reply,
    }
}

fn check(fixture: &str, case: &str) -> Outcome {
    let got = run(fixture, case);
    let at = |file: &str| format!("golden/{fixture}/{case}{file}");
    assert_eq!(got.prompt, read(&at(".txt")), "{fixture}/{case}: prompt");
    let stops: Vec<String> = serde_json::from_value(json(&at(".stops.json"))).unwrap();
    assert_eq!(got.stops, stops, "{fixture}/{case}: stop strings");
    assert_eq!(
        got.reply,
        read(&at(".reply.txt")),
        "{fixture}/{case}: cleaned reply"
    );
    got
}

#[test]
fn a_plain_instruct_chat_matches_sillytavern() {
    let got = check("plain", "normal");
    assert_eq!(got.sources.first(), Some(&Source::StoryString));
    assert_eq!(got.sources.last(), Some(&Source::ReplyPrefix));
}

#[test]
fn continuing_an_instruct_chat_matches_sillytavern() {
    check("plain", "continue");
}

#[test]
fn impersonating_in_an_instruct_chat_matches_sillytavern() {
    check("plain", "impersonate");
}

#[test]
fn a_long_chat_cut_to_fit_matches_sillytavern() {
    let got = check("long", "normal");
    assert!(
        !got.sources.contains(&Source::Chat(1)),
        "the oldest messages are cut"
    );
    assert!(got.sources.contains(&Source::Bias));
}

#[test]
fn continuing_a_long_chat_matches_sillytavern() {
    check("long", "continue");
}

#[test]
fn impersonating_in_a_long_chat_matches_sillytavern() {
    check("long", "impersonate");
}

#[test]
fn a_chat_with_world_info_and_an_authors_note_matches_sillytavern() {
    let got = check("lore", "normal");
    assert!(got.sources.contains(&Source::Injected));
    assert!(got.sources.contains(&Source::PostHistory));
    assert!(got.prompt.contains("[Bob speaks in short sentences.]"));
}
