//! The chat completion messages of a group chat, recorded from SillyTavern
//! 1.19.0 by `golden/record.mjs` for a forced speaker. The request to
//! OpenRouter carries no `name`, so a message is held to its role and text.

use serde_json::{Map, Value};
use taverne::format::card::Card;
use taverne::format::chat::Chat;
use taverne::prompt::build::chat_completion::history::Names;
use taverne::prompt::build::chat_completion::{Request, Settings, build};
use taverne::prompt::build::context::Inputs;
use taverne::prompt::build::group::party::{Member, Party};
use taverne::prompt::injection::note::Note;
use taverne::prompt::injection::sources::Sources;
use taverne::prompt::macros::context::Clock;
use taverne::prompt::macros::context::variables::Variables;
use taverne::prompt::tokens::TokenCounter;
use taverne::store::chats::Group;
use taverne::store::presets::chat_completion::Preset;
use taverne::store::settings::file::Settings as File;
use taverne::store::settings::personas;

use super::text_completion::{CAST, json, merge, read};

fn text(fields: &Map<String, Value>, key: &str, default: String) -> String {
    fields
        .get(key)
        .and_then(Value::as_str)
        .map_or(default, str::to_owned)
}

/// The builder's settings from `oai_settings`, SillyTavern's own defaults for
/// what it leaves out.
fn settings(fields: &Map<String, Value>) -> Settings {
    let defaults = Settings::default();
    Settings {
        wi_format: text(fields, "wi_format", defaults.wi_format.clone()),
        scenario_format: text(fields, "scenario_format", defaults.scenario_format.clone()),
        personality_format: text(
            fields,
            "personality_format",
            defaults.personality_format.clone(),
        ),
        new_chat_prompt: text(fields, "new_chat_prompt", defaults.new_chat_prompt.clone()),
        new_group_chat_prompt: text(
            fields,
            "new_group_chat_prompt",
            defaults.new_group_chat_prompt.clone(),
        ),
        new_example_chat_prompt: text(
            fields,
            "new_example_chat_prompt",
            defaults.new_example_chat_prompt.clone(),
        ),
        group_nudge_prompt: text(
            fields,
            "group_nudge_prompt",
            defaults.group_nudge_prompt.clone(),
        ),
        send_if_empty: text(fields, "send_if_empty", defaults.send_if_empty.clone()),
        names: fields
            .get("names_behavior")
            .and_then(Value::as_i64)
            .map_or(Names::Default, Names::of_number),
        history_step: 1,
        ..defaults
    }
}

fn messages(fixture: &str, case: &str) -> Vec<(String, String)> {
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
    let file = File::parse(&fields.to_string()).unwrap();
    let oai = fields["oai_settings"].as_object().unwrap();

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
                .find(|(owned, _)| owned == avatar)
                .map(|(owned, card)| Member {
                    avatar: owned,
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
    let persona = personas::active(&file);
    let note = Note::read(metadata, &file);
    let mut variables = Variables::default();
    let base = Inputs {
        card: Some(card),
        persona: persona.as_ref(),
        chat: Some(&chat),
        chat_id: group.chat_id(),
        clock: Clock::default(),
        random_seed: 0,
        model: "gpt-4o",
        input: "",
    }
    .context();
    let context = party.context(base, metadata, &mut variables);
    let member_depth_prompts = party.depth_prompts(&context, &mut variables);
    let depth_prompt = &card.extensions.depth_prompt;
    let injections = Sources {
        note: &note,
        chara_note: None,
        depth_prompt: (!depth_prompt.prompt.trim().is_empty()).then_some(depth_prompt),
        member_depth_prompts: &member_depth_prompts,
        persona: persona.as_ref(),
        world_info: None,
        user_messages: chat
            .messages()
            .filter(|message| message.speaker().is_user())
            .count(),
    }
    .gather();
    let names = party.names();
    let preset = Preset::from_fields(oai);
    let built = build(Request {
        preset: &preset,
        chat: &chat,
        persona_at: persona
            .as_ref()
            .map_or(personas::Position::Nowhere, |found| found.position),
        world_info: None,
        injections: &injections,
        settings: &settings(oai),
        context: &context,
        variables,
        counter: &TokenCounter::new(),
        group: Some(&names),
    });
    built
        .messages
        .iter()
        .map(|message| (message.role.as_str().to_owned(), message.text.clone()))
        .collect()
}

fn recorded(fixture: &str, case: &str) -> Vec<(String, String)> {
    json(&format!("golden/{fixture}/{case}.messages.json"))
        .as_array()
        .unwrap()
        .iter()
        .map(|message| {
            (
                message["role"].as_str().unwrap().to_owned(),
                message["content"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn check(fixture: &str, case: &str) -> Vec<(String, String)> {
    let got = messages(fixture, case);
    assert_eq!(got, recorded(fixture, case), "{fixture}: {case}");
    got
}

#[test]
fn a_group_that_swaps_cards_sends_what_sillytavern_sends() {
    let got = check("swap", "cc");
    assert_eq!(got.last().unwrap().1, "[Write the next reply only as Bob.]");
}

#[test]
fn a_group_that_joins_its_cards_sends_what_sillytavern_sends() {
    check("append", "cc");
}

#[test]
fn a_group_that_names_its_speakers_in_the_completion_sends_plain_texts() {
    let got = check("append", "cc-names");
    assert!(got.contains(&(
        "assistant".to_owned(),
        "*He stamps the water off his boots.* Four, counting the cat.".to_owned()
    )));
}

#[test]
fn a_group_that_joins_muted_cards_sends_what_sillytavern_sends() {
    check("append-disabled", "cc");
}
