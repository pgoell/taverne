//! The injections SillyTavern 1.19.0 itself records for `golden/cases.json`,
//! written by `golden/record.mjs`. The recorder holds that release's
//! `getExtensionPrompt`, `doChatInject`, `populationInjectionPrompts` and
//! `formatInstructModeChat` verbatim, so a golden that no longer matches says
//! taverne reads one of those four differently.

use serde_json::{Value, json};
use taverne::format::card::DepthPrompt;
use taverne::prompt::injection::note::{CharaNote, CharaPlace, Note};
use taverne::prompt::injection::prompts::{
    AUTHORS_NOTE, DEPTH_PROMPT, Message, PERSONA_DESCRIPTION, Place, Prompts, splice,
};
use taverne::prompt::injection::sources::Sources;
use taverne::prompt::injection::summary::Summary;
use taverne::prompt::macros::context::variables::Variables;
use taverne::prompt::template::instruct::{Instruct, Role as Speaks, Turn};
use taverne::prompt::world_info::activation::{Activated, Active, DepthGroup};
use taverne::prompt::world_info::book;
use taverne::store::settings::personas::{Position, Role};

use super::{cases, context, persona, read};

fn entry(content: &str) -> Active {
    Active {
        book: "lore".to_owned(),
        uid: 1,
        content: content.to_owned(),
    }
}

/// The sources behind `cases.json`'s `prompts`: the chat's summary and an
/// author's note in the chat at depth one, the character's own note after it, the world info entries
/// around it and at that same depth and role, the card's depth prompt deeper
/// down, and the persona's description beside the note.
fn recorded() -> Prompts {
    let note = Note {
        text: "Keep {{user}} guessing.".to_owned(),
        interval: 1,
        place: Place::InChat,
        depth: 1,
        role: Role::System,
    };
    let chara = CharaNote {
        text: "Signed, Zoe.".to_owned(),
        used: true,
        place: CharaPlace::After,
    };
    let card = DepthPrompt {
        prompt: "Zoe never lies.".to_owned(),
        depth: 2,
        role: "assistant".to_owned(),
        ..DepthPrompt::default()
    };
    let who = persona("{{user}} is a surveyor.", Position::AtDepth, 1, Role::User);
    let activated = Activated {
        an_top: vec![entry("Lore above.")],
        an_bottom: vec![entry("Lore below.")],
        at_depth: vec![DepthGroup {
            depth: 1,
            role: book::Role::System,
            entries: vec![entry("The hall is flooded.")],
        }],
        ..Activated::default()
    };
    let summary = Summary {
        text: "[Summary: Ada found the gate open.]".to_owned(),
        place: Place::InChat,
        depth: 1,
        role: Role::System,
    };
    Sources {
        summary: Some(&summary),
        note: &note,
        chara_note: Some(&chara),
        depth_prompt: Some(&card),
        member_depth_prompts: &[],
        persona: Some(&who),
        world_info: Some(&activated),
        user_messages: 2,
    }
    .gather()
}

fn chat() -> Vec<Message> {
    cases()["chat"]
        .as_array()
        .expect("the chat is a list")
        .iter()
        .map(|message| Message {
            role: if message["is_user"].as_bool() == Some(true) {
                Speaks::User
            } else {
                Speaks::Assistant
            },
            name: message["name"].as_str().expect("a name").to_owned(),
            text: message["mes"].as_str().expect("a text").to_owned(),
            injected: false,
        })
        .collect()
}

/// The prompts the recorder was given, so that a case the recorder and taverne
/// read differently fails here rather than only in the two goldens below.
#[test]
fn the_sources_raise_the_prompts_the_goldens_were_recorded_from() {
    let raised = recorded();
    let mut wrong = Vec::new();
    let want = cases()["prompts"].clone();
    let keys = [
        "1_memory",
        "2_floating_prompt",
        "DEPTH_PROMPT",
        "PERSONA_DESCRIPTION",
        "customDepthWI_1_0",
    ];
    for key in keys {
        let found = raised.get(key).map(|prompt| {
            json!({
                "value": prompt.text,
                "position": prompt.place.number(),
                "depth": prompt.depth,
                "role": prompt.role.number(),
            })
        });
        if found.as_ref() != Some(&want[key]) {
            wrong.push(format!("{key}: want {}, got {found:?}", want[key]));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(
        keys.len(),
        want.as_object().expect("an object").len(),
        "the recorder was given prompts this test does not raise"
    );
}

/// The chat completion path: `populationInjectionPrompts` splices the prompts
/// into the message list and the builder sends role and content.
#[test]
fn the_chat_completion_messages_match_the_ones_recorded_from_sillytavern() {
    let spliced = splice(
        &recorded(),
        &chat(),
        &context(),
        &mut Variables::new(None, None),
        false,
    );
    let got: Vec<Value> = spliced
        .iter()
        .map(|message| {
            let mut fields = json!({
                "role": match message.role {
                    Speaks::System => "system",
                    Speaks::User => "user",
                    Speaks::Assistant => "assistant",
                },
                "content": message.text,
            });
            if message.injected {
                fields["injected"] = Value::Bool(true);
            }
            fields
        })
        .collect();
    let want: Value =
        serde_json::from_str(&read("golden/chat-completion.json")).expect("the golden parses");
    assert_eq!(Value::Array(got), want);
}

/// The text completion path: `doChatInject` splices the prompts in and the
/// instruct template wraps every message alike, the injected ones included.
///
/// Every message takes the middle sequences, because which message takes the
/// first or the last one is the builder's to decide.
#[test]
fn the_text_completion_prompt_matches_the_one_recorded_from_sillytavern() {
    let template = Instruct::from_value(&cases()["instruct"]);
    let got: String = splice(
        &recorded(),
        &chat(),
        &context(),
        &mut Variables::new(None, None),
        false,
    )
    .iter()
    .map(|message| {
        template.format(
            &message.line(Turn::Middle, false),
            &context(),
            &mut Variables::new(None, None),
        )
    })
    .collect();
    assert_eq!(got, read("golden/text-completion.txt"));
}

/// The two places that do not go in the chat: the text above and below the
/// story string, `getExtensionPrompt`'s `anchorBefore` and `anchorAfter`.
#[test]
fn the_story_string_anchors_match_the_ones_recorded_from_sillytavern() {
    let want: Value = serde_json::from_str(&read("golden/anchors.json")).expect("it parses");
    let mut wrong = Vec::new();
    for (one, recorded) in cases()["anchors"]
        .as_array()
        .expect("a list")
        .iter()
        .zip(want.as_array().expect("a list"))
    {
        let mut raised = Prompts::default();
        for (key, prompt) in one["prompts"].as_object().expect("an object") {
            raised.set(
                key,
                prompt["value"].as_str().expect("a value"),
                Place::of(prompt["position"].as_i64().expect("a position")),
                prompt["depth"].as_i64().expect("a depth"),
                Role::of(prompt["role"].as_i64().expect("a role")),
            );
        }
        let got = json!({
            "label": one["label"],
            "before": raised.text(Place::BeforePrompt, &context(), &mut Variables::new(None, None)),
            "after": raised.text(Place::InPrompt, &context(), &mut Variables::new(None, None)),
        });
        if &got != recorded {
            wrong.push(format!("want {recorded}, got {got}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Nothing in the injection pass reads [`AUTHORS_NOTE`], [`DEPTH_PROMPT`] or
/// [`PERSONA_DESCRIPTION`] back from a key written here, so a key that drifts
/// from SillyTavern's would move the order of the prompts at one depth without
/// any other test noticing.
#[test]
fn the_keys_are_the_ones_sillytavern_raises_the_prompts_under() {
    assert_eq!(AUTHORS_NOTE, "2_floating_prompt");
    assert_eq!(DEPTH_PROMPT, "DEPTH_PROMPT");
    assert_eq!(PERSONA_DESCRIPTION, "PERSONA_DESCRIPTION");
}
