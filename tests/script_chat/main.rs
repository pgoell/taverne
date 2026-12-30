//! The commands that read and write the open chat, run against a real chat
//! file in a data folder of its own.

mod file;
mod messages;
mod swipes;
mod vars;

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Map, Value as Json};
use taverne::api::state::Shared;
use taverne::extensions::script::commands::registry;
use taverne::extensions::script::parse::Flags;
use taverne::extensions::script::run::effect::{Abort, Event, Sink};
use taverne::extensions::script::run::error::Error;
use taverne::extensions::script::run::{Runtime, Setting, Site};
use taverne::format::card::Card;
use taverne::format::chat::{Chat, Header};
use taverne::prompt::macros::context::Context;
use taverne::prompt::macros::context::variables::Variables;
use taverne::store::characters::Characters;
use taverne::store::data_dir::{DataDir, Kind};

/// The card the fixture chat belongs to.
pub const CARD: &str = "Ada";

/// Another card in the same folder, which `/sendas` and `/message-name` can
/// name.
pub const OTHER: &str = "Chloe";

/// The chat the commands run in.
pub const CHAT: &str = "Ada - 2026";

/// A chat as SillyTavern writes one: the header line, then a greeting from the
/// character and one message from the user.
pub const FIXTURE: &str = concat!(
    r#"{"user_name":"User","character_name":"Ada","chat_metadata":{"integrity":"abc"}}"#,
    "\n",
    r#"{"name":"Ada","is_user":false,"is_system":false,"send_date":"2026-01-05T09:03:07.042Z","mes":"Hello there.","extra":{}}"#,
    "\n",
    r#"{"name":"User","is_user":true,"is_system":false,"send_date":"2026-01-05T09:04:11.500Z","mes":"Hello, Ada.","extra":{}}"#,
);

/// A data folder holding the fixture chat, with the state the runtime reaches
/// it through. The folder goes when the scene drops.
pub struct Scene {
    root: PathBuf,
    state: Shared,
    chat: String,
    variables: Variables,
}

impl Scene {
    /// A scene holding [`FIXTURE`].
    pub fn new(label: &str) -> Self {
        Self::of(label, FIXTURE)
    }

    /// A scene whose chat file holds `text`.
    pub fn of(label: &str, text: &str) -> Self {
        static MADE: AtomicU64 = AtomicU64::new(0);
        let turn = MADE.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("taverne-{}-{label}-{turn}", std::process::id()));
        drop(fs::remove_dir_all(&root));
        let data = root.join("data");
        fs::create_dir_all(&data).expect("a data folder");
        let data = DataDir::open(&data).expect("the data folder opens");
        for named in [CARD, OTHER] {
            let card = Card {
                name: named.to_owned(),
                ..Card::default()
            };
            Characters::new(data.clone())
                .create(&card, None)
                .expect("the card is written");
        }
        let path = data
            .file(Kind::Chats, &[CARD, &format!("{CHAT}.jsonl")])
            .expect("a chat path");
        fs::create_dir_all(path.parent().expect("a chats folder")).expect("the folder is made");
        fs::write(&path, text).expect("the fixture chat");
        Self {
            root,
            state: Shared::new(data, "http://127.0.0.1:1/api/v1"),
            chat: CHAT.to_owned(),
            variables: Variables::default(),
        }
    }

    /// Gives the card `stem` a nickname, making the card where there is none.
    pub fn nickname(&self, stem: &str, nickname: &str) {
        let characters = Characters::new(self.state.data().clone());
        let mut card = match characters.read(stem) {
            Ok(found) => found.card,
            Err(_) => {
                let card = Card {
                    name: stem.to_owned(),
                    ..Card::default()
                };
                characters.create(&card, None).expect("the card").card
            }
        };
        card.nickname = Some(nickname.to_owned());
        characters.edit(stem, &card).expect("the card is written");
    }

    /// Starts the chat's variables off as `held`, which is what a card or an
    /// earlier run left in `chat_metadata.variables`.
    pub fn holding(mut self, name: &str, value: Json) -> Self {
        let mut held = Map::new();
        held.insert(name.to_owned(), value);
        self.variables = Variables::new(Some(&held), None);
        self
    }

    /// Runs `script` and answers what it left in the pipe.
    pub fn pipe(&mut self, script: &str) -> String {
        self.run(script)
            .pipe
            .unwrap_or_else(|error| panic!("{script} should run: {error}"))
    }

    /// Runs `script` and answers why it stopped.
    pub fn failure(&mut self, script: &str) -> Error {
        self.run(script).pipe.expect_err("the script should fail")
    }

    /// Runs `script` against the scene's chat.
    pub fn run(&mut self, script: &str) -> Ran {
        let registry = registry();
        let context = Context {
            user: "User".to_owned(),
            char: CARD.to_owned(),
            ..Context::default()
        };
        let (out, mut events) = tokio::sync::mpsc::channel(256);
        let sink = Sink::new(out);
        let block = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime");
        let site = Site {
            card: Some(CARD.to_owned()),
            chat: self.chat.clone(),
        };
        let mut variables = std::mem::take(&mut self.variables);
        let (pipe, named) = block.block_on(async {
            let mut runtime = Runtime::new(Setting {
                registry: &registry,
                variables: &mut variables,
                context: &context,
                state: &self.state,
                sink: &sink,
                abort: Abort::default(),
                site,
                flags: Flags::default(),
            });
            let pipe = runtime.script(script).await.map(|value| value.text());
            (pipe, runtime.site().chat.clone())
        });
        self.variables = variables;
        self.chat = named;
        let mut sent = Vec::new();
        while let Ok(event) = events.try_recv() {
            sent.push(event);
        }
        Ran { pipe, events: sent }
    }

    /// The chat file as it now stands.
    pub fn file(&self) -> Chat {
        Chat::parse(&self.text(&self.chat))
    }

    /// One chat file of the card, as text.
    pub fn text(&self, chat: &str) -> String {
        let path = self
            .state
            .data()
            .file(Kind::Chats, &[CARD, &format!("{chat}.jsonl")])
            .expect("a chat path");
        fs::read_to_string(path).expect("the chat is readable")
    }

    /// The names of the card's chat files, sorted.
    pub fn chats(&self) -> Vec<String> {
        let folder = self
            .state
            .data()
            .file(Kind::Chats, &[CARD])
            .expect("a chats folder");
        let mut found: Vec<String> = fs::read_dir(folder)
            .expect("the folder is readable")
            .map(|entry| {
                entry
                    .expect("an entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        found.sort();
        found
    }

    /// The chat's own variables, as the run left them.
    pub fn variables(&self) -> &Map<String, Json> {
        self.variables.chat()
    }

    /// The variables every chat shares, as the run left them.
    pub fn shared(&self) -> &Map<String, Json> {
        self.variables.global()
    }

    /// The chat's `chat_metadata`, as the file holds it.
    pub fn metadata(&self) -> Map<String, Json> {
        self.file()
            .header()
            .and_then(Header::metadata)
            .cloned()
            .unwrap_or_default()
    }

    /// The name its file now carries.
    pub fn named(&self) -> &str {
        &self.chat
    }
}

impl Drop for Scene {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.root));
    }
}

/// What one run left behind.
pub struct Ran {
    pub pipe: Result<String, Error>,
    pub events: Vec<Event>,
}

impl Ran {
    /// The text the run's `output` events carry, which is what a command says
    /// where SillyTavern shows a warning and carries on.
    pub fn said(&self) -> Vec<String> {
        self.events
            .iter()
            .filter_map(|event| match event {
                Event::Output { text } => Some(text.clone()),
                _ => None,
            })
            .collect()
    }
}

/// One message of a chat as a test names it: who sent it and what it says.
pub fn spoken(held: &Chat) -> Vec<(String, String)> {
    held.messages()
        .map(|message| {
            (
                (*message.speaker().name()).to_owned(),
                message.text().to_owned(),
            )
        })
        .collect()
}
