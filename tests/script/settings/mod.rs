//! The commands over the settings and the files around them, each run
//! against a data folder of its own and checked on what the next prompt is
//! built from rather than on the keys the command wrote.
//!
//! One module per area of the commands: `prompt` covers the templates and
//! the chat completion preset's entries, which one preset holds together.

mod bank;
mod connection;
mod prompt;
mod reasoning;
mod regex;
mod tools;

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Value as Json, json};
use taverne::api::state::Shared;
use taverne::extensions::script::commands::registry;
use taverne::extensions::script::parse::Flags;
use taverne::extensions::script::run::effect::{Abort, Sink};
use taverne::extensions::script::run::error::Error;
use taverne::extensions::script::run::{Runtime, Setting, Site};
use taverne::format::card::Card;
use taverne::format::chat::Chat;
use taverne::prompt::build::chat_completion::settings::Settings as Shape;
use taverne::prompt::build::chat_completion::{Request, build as build_messages};
use taverne::prompt::build::context::{Inputs, Kind};
use taverne::prompt::build::text_completion::build::{Inputs as Turn, build};
use taverne::prompt::build::text_completion::options::Options;
use taverne::prompt::injection::note::Note;
use taverne::prompt::injection::prompts::Prompts;
use taverne::prompt::macros::context::variables::Variables;
use taverne::prompt::macros::context::{Clock, Context};
use taverne::prompt::tokens::TokenCounter;
use taverne::store::characters::Characters;
use taverne::store::data_dir::{DataDir, Kind as Folder};
use taverne::store::presets::chat_completion::Preset;
use taverne::store::presets::folder::Folder as PresetFolder;
use taverne::store::settings::file::Settings;
use taverne::store::settings::personas::Position;

/// The instruct template the fixture writes, whose sequences show up in a
/// text completion prompt built with it.
pub const TERSE: &str = "Terse";

/// A second instruct template, so that selecting one is a choice.
pub const LOUD: &str = "Loud";

/// The context template the fixture writes, whose story string holds a
/// marker no other part of a prompt carries.
pub const SLIM: &str = "Slim";

/// The system prompt the fixture writes.
pub const PLAIN: &str = "Plain";

/// A data folder of its own for one test, holding the templates, the system
/// prompts and the chat completion presets a settings command picks from.
pub struct Fixture {
    root: PathBuf,
    /// One server state for the whole fixture, so that what a run keeps in
    /// memory, such as the tools it registered, the next run still sees.
    state: Shared,
}

impl Fixture {
    pub fn new(label: &str) -> Self {
        static MADE: AtomicU64 = AtomicU64::new(0);
        let turn = MADE.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("taverne-{}-{label}-{turn}", std::process::id()));
        drop(fs::remove_dir_all(&root));
        fs::create_dir_all(root.join("data")).expect("a scratch data folder");
        let data = DataDir::open(&root.join("data")).expect("the data folder opens");
        let made = Self {
            state: Shared::new(data, "http://127.0.0.1:1/api/v1"),
            root,
        };
        made.fill();
        made
    }

    fn fill(&self) {
        let data = self.data();
        let card = Card {
            name: CARD.to_owned(),
            description: "<<the card>>".to_owned(),
            ..Card::default()
        };
        let made = Characters::new(data.clone())
            .create(&card, None)
            .expect("the card is written");
        assert_eq!(made.stem, CARD, "the fixture card took another file name");
        let path = data
            .file(Folder::Chats, &[CARD, &format!("{CHAT_NAME}.jsonl")])
            .expect("a chat path");
        data.write(&path, &mut CHAT.as_bytes())
            .expect("the chat is written");
        self.put(
            Folder::Instruct,
            TERSE,
            &instruct(TERSE, "<<in>>", "<<out>>"),
        );
        self.put(Folder::Instruct, LOUD, &instruct(LOUD, "[IN]", "[OUT]"));
        self.put(
            Folder::Context,
            SLIM,
            &json!({
                "name": SLIM,
                "story_string": "<<slim>>\n{{#if system}}{{system}}\n{{/if}}{{#if description}}{{description}}\n{{/if}}{{trim}}",
                "example_separator": "",
                "chat_start": "",
                "story_string_position": 0,
                "story_string_role": 0,
            }),
        );
        self.put(
            Folder::Sysprompt,
            PLAIN,
            &json!({"name": PLAIN, "content": "<<plain system>>", "post_history": ""}),
        );
        self.put(
            Folder::OpenAiSettings,
            "Spare",
            &json!({"temperature": 0.5, "custom_prompt_post_processing": "merge"}),
        );
        self.put(
            Folder::OpenAiSettings,
            "Rich",
            &json!({
                "temperature": 0.9,
                "prompts": [{"identifier": "main", "name": "Main Prompt", "content": "be brief"}],
                "prompt_order": [{"character_id": 100_001, "order": [{"identifier": "main", "enabled": true}]}],
            }),
        );
        let data = self.data();
        let text = Json::Object(serde_json::Map::new()).to_string();
        data.write(&data.settings(), &mut text.as_bytes())
            .expect("the settings are written");
    }

    fn put(&self, kind: Folder, name: &str, fields: &Json) {
        let data = self.data();
        let path = data
            .file(kind, &[&format!("{name}.json")])
            .expect("a file name");
        let text = fields.to_string();
        data.write(&path, &mut text.as_bytes())
            .unwrap_or_else(|error| panic!("{} is written: {error}", path.display()));
    }

    pub fn data(&self) -> DataDir {
        DataDir::open(&self.root.join("data")).expect("the data folder opens")
    }

    /// Runs `script` against this folder and answers the pipe it ends with.
    pub fn run(&self, script: &str) -> String {
        self.ran(script)
            .unwrap_or_else(|error| panic!("{script} should run: {error}"))
    }

    /// Runs `script` and answers the pipe or why it stopped.
    pub fn ran(&self, script: &str) -> Result<String, Error> {
        let state = &self.state;
        let registry = registry();
        let mut variables = Variables::default();
        let context = Context::default();
        let (out, _events) = tokio::sync::mpsc::channel(256);
        let sink = Sink::new(out);
        let block = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime");
        block.block_on(async {
            let mut runtime = Runtime::new(Setting {
                registry: &registry,
                variables: &mut variables,
                context: &context,
                state,
                sink: &sink,
                abort: Abort::default(),
                site: Site {
                    card: Some(CARD.to_owned()),
                    chat: CHAT_NAME.to_owned(),
                },
                flags: Flags::default(),
            });
            runtime.script(script).await.map(|value| value.text())
        })
    }

    /// Writes a picture into the gallery folder of `card` and answers the
    /// URL it is reached by.
    pub fn picture(&self, card: &str, name: &str) -> String {
        let data = self.data();
        let path = data
            .file(Folder::UserImages, &[card, name])
            .expect("a gallery path");
        data.write(&path, &mut b"not really a picture".as_slice())
            .expect("the picture is written");
        format!("/user/images/{card}/{name}")
    }

    /// Writes a reasoning template and makes it the one in force, so that
    /// the commands that split and join a block have markers to work by.
    pub fn reasoning_template(&self, name: &str, prefix: &str, suffix: &str, separator: &str) {
        self.put(
            Folder::Reasoning,
            name,
            &json!({
                "name": name,
                "prefix": prefix,
                "suffix": suffix,
                "separator": separator,
            }),
        );
        assert_eq!(
            self.run(&format!("/reasoning-template {name}")),
            name,
            "the template is selected"
        );
    }

    /// Puts `scripts` in the settings as the regex extension's own list.
    pub fn regex(&self, scripts: Json) {
        Settings::change::<_, taverne::store::settings::file::SettingsError>(
            &self.data(),
            |settings| {
                settings.set(&["extension_settings", "regex"], scripts.clone());
                Ok(())
            },
        )
        .expect("the scripts are written");
    }

    /// Puts `presets` in the settings as the regex presets.
    pub fn presets(&self, presets: Json) {
        Settings::change::<_, taverne::store::settings::file::SettingsError>(
            &self.data(),
            |settings| {
                settings.set(&["extension_settings", "regex_presets"], presets.clone());
                Ok(())
            },
        )
        .expect("the presets are written");
    }

    /// Makes `name` the chat completion preset the settings select, which
    /// the preset entry commands work on.
    pub fn select(&self, name: &str) {
        Settings::change::<_, taverne::store::settings::file::SettingsError>(
            &self.data(),
            |settings| {
                settings.set_preset(name);
                Ok(())
            },
        )
        .expect("the preset is selected");
    }

    /// The chat completion preset `name` as the folder now holds it.
    pub fn preset(&self, name: &str) -> Json {
        let fields = PresetFolder::new(&self.data(), Folder::OpenAiSettings)
            .read(name)
            .expect("the preset is read");
        Json::Object(fields)
    }

    /// The `settings.json` as it now stands.
    pub fn settings(&self) -> Settings {
        Settings::read(&self.data()).expect("the settings are read")
    }

    /// The chat file as it now stands.
    pub fn chat(&self) -> Chat {
        let path = self
            .data()
            .file(Folder::Chats, &[CARD, &format!("{CHAT_NAME}.jsonl")])
            .expect("a chat path");
        Chat::parse(&fs::read_to_string(&path).expect("the chat is read"))
    }

    /// The texts of the chat completion prompt the settings now build, each
    /// message in the order the preset the settings select puts them, which
    /// is what `/preset` has to change.
    pub fn messages(&self) -> Vec<String> {
        let settings = self.settings();
        let name = settings.preset().expect("a preset is selected");
        let fields = PresetFolder::new(&self.data(), Folder::OpenAiSettings)
            .read(name)
            .expect("the selected preset is read");
        let preset = Preset::from_fields(&fields);
        let shape = Shape::from_preset(&preset);
        let card = Card {
            name: CARD.to_owned(),
            description: "<<the card>>".to_owned(),
            ..Card::default()
        };
        let chat = Chat::parse(CHAT);
        let inputs = Inputs {
            card: Some(&card),
            persona: None,
            chat: Some(&chat),
            chat_id: CHAT_NAME,
            clock: Clock::default(),
            random_seed: 0,
            model: "fake-model",
            input: "",
        };
        let context = inputs.context();
        build_messages(Request {
            preset: &preset,
            chat: &chat,
            persona_at: Position::Nowhere,
            world_info: None,
            injections: &Prompts::default(),
            settings: &shape,
            kind: Kind::Normal,
            group: None,
            context: &context,
            variables: inputs.variables(None),
            counter: &TokenCounter::new(),
        })
        .messages
        .into_iter()
        .map(|message| message.text)
        .collect()
    }

    /// The text completion prompt the settings now build, which is what a
    /// template command has to change.
    pub fn prompt(&self) -> String {
        let options = Options::read(&self.settings()).expect("the options are read");
        let card = Card {
            name: CARD.to_owned(),
            description: "<<the card>>".to_owned(),
            ..Card::default()
        };
        let chat = Chat::parse(CHAT);
        let context = Inputs {
            card: Some(&card),
            persona: None,
            chat: Some(&chat),
            chat_id: "settings",
            clock: Clock::default(),
            random_seed: 0,
            model: "fake-model",
            input: "",
        }
        .context();
        let note = Note::read(None, &self.settings());
        let mut variables = Variables::default();
        build(
            &Turn {
                card: &card,
                persona: None,
                chat: &chat,
                world_info: None,
                note: &note,
                chara_note: None,
                group: None,
                member_depth_prompts: &[],
                summary: None,
                kind: Kind::Normal,
            },
            &options,
            &context,
            &mut variables,
            &|text| text.len(),
        )
        .expect("the prompt is built")
        .text
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.root));
    }
}

/// The card the fixture's chat belongs to.
pub const CARD: &str = "Ada";

/// That chat, without `.jsonl`.
pub const CHAT_NAME: &str = "Ada - 2026";

/// A chat with one message from the user and one from the character, the
/// second holding reasoning the model sent. The user's message gives a
/// prompt built in instruct mode both of the template's sequences.
const CHAT: &str = concat!(
    r#"{"user_name":"User","character_name":"Ada"}"#,
    "\n",
    r#"{"name":"User","is_user":true,"mes":"hello"}"#,
    "\n",
    r#"{"name":"Ada","is_user":false,"mes":"hi","extra":{"reasoning":"they greeted me","reasoning_type":"model"}}"#,
);

/// An instruct template whose sequences name themselves, so that a prompt
/// built with it says which template built it.
fn instruct(name: &str, input: &str, output: &str) -> Json {
    json!({
        "name": name,
        "input_sequence": input,
        "output_sequence": output,
        "system_sequence": "",
        "wrap": false,
        "macro": true,
    })
}
