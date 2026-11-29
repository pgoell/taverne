//! The text completion builder, against prompts recorded from SillyTavern
//! 1.19.0 and against the rules it follows one at a time.

mod clean;
mod examples;
mod golden;
mod quiet;
mod rules;

use std::path::Path;

use serde_json::Value;
use taverne::format::card::Card;
use taverne::format::chat::Chat;
use taverne::prompt::build::context::Inputs;
use taverne::prompt::build::context::Kind;
use taverne::prompt::build::text_completion::build::{Inputs as Turn, Prompt, build};
use taverne::prompt::build::text_completion::options::Options;
use taverne::prompt::injection::note::Note;
use taverne::prompt::macros::context::variables::Variables;
use taverne::prompt::macros::context::{Clock, Context};
use taverne::store::settings::file::Settings;
use taverne::store::settings::personas::{self, Persona};

pub fn read(path: &str) -> String {
    let at = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/prompt/text_completion")
        .join(path);
    std::fs::read_to_string(&at).unwrap_or_else(|why| panic!("{}: {why}", at.display()))
}

pub fn json(path: &str) -> Value {
    serde_json::from_str(&read(path)).unwrap()
}

/// SillyTavern's `guesstimate`, the count its "None" tokenizer gives:
/// `Math.ceil(bytes / 3.35)`.
pub fn guesstimate(text: &str) -> usize {
    (text.len() * 100).div_ceil(335)
}

/// The macro context of a turn, as the shared context step reads it.
pub fn context(card: &Card, persona: Option<&Persona>, chat: &Chat) -> Context {
    Inputs {
        card: Some(card),
        persona,
        chat: Some(chat),
        chat_id: "golden",
        clock: Clock::default(),
        random_seed: 0,
        model: "fake-model",
        input: "",
    }
    .context()
}

/// One recorded fixture's inputs, read as a caller reads them.
pub struct Fixture {
    pub settings: Settings,
    pub options: Options,
    pub card: Card,
    pub chat: Chat,
    pub persona: Option<Persona>,
    pub note: Note,
    pub patch: Value,
}

impl Fixture {
    pub fn read(name: &str) -> Self {
        let at = |file: &str| format!("golden/{name}/{file}");
        let settings = Settings::parse(&read(&at("settings.json"))).unwrap();
        let options = Options::read(&settings).unwrap();
        let chat = Chat::parse(&read(&at("chat.jsonl")));
        let note = Note::read(
            chat.header().and_then(|header| header.metadata()),
            &settings,
        );
        Self {
            persona: personas::active(&settings),
            card: Card::from_value(&json(&at("card.json"))),
            patch: json(&at("patch.json")),
            settings,
            options,
            chat,
            note,
        }
    }

    pub fn context(&self) -> Context {
        context(&self.card, self.persona.as_ref(), &self.chat)
    }

    /// The prompt for a turn of `kind`, with no world info.
    pub fn prompt(&self, kind: Kind) -> Prompt {
        let turn = Turn {
            summary: None,
            card: &self.card,
            persona: self.persona.as_ref(),
            chat: &self.chat,
            world_info: None,
            note: &self.note,
            chara_note: None,
            group: None,
            member_depth_prompts: &[],
            kind,
        };
        let context = self.context();
        build(
            &turn,
            &self.options,
            &context,
            &mut Variables::default(),
            &guesstimate,
        )
        .unwrap()
    }
}
