mod characters;
mod members;
mod personas;
mod tags;
mod worlds;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Map, Value, json};
use taverne::api::state::Shared;
use taverne::extensions::script::commands::registry;
use taverne::extensions::script::parse::Flags;
use taverne::extensions::script::run::effect::{Abort, Sink};
use taverne::extensions::script::run::error::Error;
use taverne::extensions::script::run::{Runtime, Setting, Site};
use taverne::format::card::Card;
use taverne::prompt::macros::context::Context;
use taverne::prompt::macros::context::variables::Variables;
use taverne::store::characters::Characters;
use taverne::store::chats::{Groups, NewGroup};
use taverne::store::data_dir::{DataDir, Kind};

/// The card every test starts with.
pub const CARD: &str = "Ada";

/// That card's chat, without `.jsonl`.
pub const CHAT: &str = "Ada - 2026";

/// The chat the fixture writes: a header and two messages, one the user's.
const LINES: &str = concat!(
    r#"{"user_name":"User","character_name":"Ada","chat_metadata":{"integrity":"abc"}}"#,
    "\n",
    r#"{"name":"Ada","is_user":false,"mes":"The hall is warm."}"#,
    "\n",
    r#"{"name":"User","is_user":true,"mes":"It is."}"#,
);

/// A data folder of its own for one test, with a card and a chat in it, and
/// the folder goes when the test ends.
pub struct Folder {
    root: PathBuf,
}

impl Folder {
    /// A folder holding the card `Ada` and its chat.
    pub fn new(label: &str) -> Self {
        static MADE: AtomicU64 = AtomicU64::new(0);
        let turn = MADE.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "taverne-stores-{}-{label}-{turn}",
            std::process::id()
        ));
        drop(fs::remove_dir_all(&root));
        fs::create_dir_all(&root).expect("a scratch data folder");
        let made = Self { root };
        made.card(CARD);
        made.write(Kind::Chats, &[CARD, &format!("{CHAT}.jsonl")], LINES);
        made
    }

    /// Writes a card named `name` and answers the stem it took.
    pub fn card(&self, name: &str) -> String {
        let card = Card {
            name: name.to_owned(),
            ..Card::default()
        };
        Characters::new(self.data())
            .create(&card, None)
            .expect("the card is written")
            .stem
    }

    /// Gives the card `stem` a nickname.
    pub fn nickname(&self, stem: &str, nickname: &str) {
        let card = Card {
            nickname: Some(nickname.to_owned()),
            ..self.read_card(stem)
        };
        Characters::new(self.data())
            .edit(stem, &card)
            .expect("the card is written");
    }

    /// Writes a group called `name` with `members` in it and answers its id.
    pub fn group(&self, name: &str, members: &[&str]) -> String {
        let new = NewGroup {
            name: Some(name.to_owned()),
            members: members.iter().map(|one| (*one).to_owned()).collect(),
            ..NewGroup::default()
        };
        Groups::new(self.data())
            .create(new, taverne::format::chat::Timestamp::from_unix_millis(0))
            .expect("the group is written")
            .id()
            .to_owned()
    }

    /// Writes the lorebook `name` holding `entries`.
    pub fn book(&self, name: &str, entries: Value) {
        self.write(
            Kind::Worlds,
            &[&format!("{name}.json")],
            &json!({"entries": entries}).to_string(),
        );
    }

    /// Writes `settings.json`.
    pub fn settings(&self, settings: &Value) {
        let path = self.data().settings();
        self.put(&path, &settings.to_string());
    }

    pub fn data(&self) -> DataDir {
        DataDir::open(&self.root).expect("the data folder opens")
    }

    /// The card `<stem>.png` holds, as it now stands.
    pub fn read_card(&self, stem: &str) -> Card {
        Characters::new(self.data())
            .read(stem)
            .unwrap_or_else(|error| panic!("{stem} is readable: {error}"))
            .card
    }

    /// `settings.json` as it now stands, or an empty object when there is
    /// none.
    pub fn read_settings(&self) -> Value {
        let path = self.data().settings();
        match fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).expect("the settings are JSON"),
            Err(_) => json!({}),
        }
    }

    /// The lorebook `name` as the file now holds it.
    pub fn read_book(&self, name: &str) -> Value {
        let path = self.path(Kind::Worlds, &[&format!("{name}.json")]);
        let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{name}: {error}"));
        serde_json::from_str(&text).expect("a lorebook is JSON")
    }

    /// The group `id` as the file now holds it.
    pub fn read_group(&self, id: &str) -> Map<String, Value> {
        Groups::new(self.data())
            .get(id)
            .unwrap_or_else(|error| panic!("{id}: {error}"))
            .fields()
            .clone()
    }

    /// The lines of the fixture's chat, header first.
    pub fn read_chat(&self) -> Vec<Value> {
        self.read_lines(CARD, CHAT)
    }

    /// The lines of one chat of one character, header first.
    pub fn read_lines(&self, stem: &str, chat: &str) -> Vec<Value> {
        let path = self.path(Kind::Chats, &[stem, &format!("{chat}.jsonl")]);
        let text = fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{} is readable: {error}", path.display()));
        taverne::format::chat::parse(&text)
    }

    /// The fixture chat's `chat_metadata`.
    pub fn read_metadata(&self) -> Value {
        self.read_chat()
            .first()
            .and_then(|header| header.get("chat_metadata").cloned())
            .unwrap_or(Value::Null)
    }

    /// Whether the folder holds a lorebook called `name`.
    pub fn has_book(&self, name: &str) -> bool {
        self.path(Kind::Worlds, &[&format!("{name}.json")])
            .is_file()
    }

    fn write(&self, kind: Kind, names: &[&str], text: &str) {
        let path = self.path(kind, names);
        self.put(&path, text);
    }

    fn put(&self, path: &Path, text: &str) {
        self.data()
            .write(path, &mut text.as_bytes())
            .unwrap_or_else(|error| panic!("{} is written: {error}", path.display()));
    }

    fn path(&self, kind: Kind, names: &[&str]) -> PathBuf {
        self.data().file(kind, names).expect("a path")
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.root));
    }
}

/// Runs `script` in the folder's own chat and answers the pipe it ends with.
pub fn pipe(folder: &Folder, script: &str) -> String {
    ran(folder, script).unwrap_or_else(|error| panic!("{script} should run: {error}"))
}

/// Runs `script` and answers why it stopped.
pub fn failure(folder: &Folder, script: &str) -> Error {
    ran(folder, script).expect_err("the script should fail")
}

/// Runs `script` against the folder, in the chat `Ada - 2026` of the card
/// `Ada`, which is the site the script route gives a run.
pub fn ran(folder: &Folder, script: &str) -> Result<String, Error> {
    let state = Shared::new(folder.data(), "http://127.0.0.1:1/api/v1");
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
            state: &state,
            sink: &sink,
            abort: Abort::default(),
            site: Site {
                card: Some(CARD.to_owned()),
                chat: CHAT.to_owned(),
            },
            flags: Flags::default(),
        });
        runtime.script(script).await.map(|value| value.text())
    })
}
