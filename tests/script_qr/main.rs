//! The twenty quick reply commands and the eight automatic runs, against real
//! set files in a data folder of its own.

mod context;
mod replies;
mod running;
mod sets;
mod triggers;

use std::fs;
use std::future::Future;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Map, Value as Json, json};
use taverne::api::state::Shared;
use taverne::extensions::script::run::Site;
use taverne::extensions::script::run::effect::{Abort, Event, Sink};
use taverne::extensions::script::run::error::Error;
use taverne::extensions::script::run::value::Value;
use taverne::extensions::script::session::Session;
use taverne::format::card::Card;
use taverne::format::chat::{Chat, Header};
use taverne::store::characters::Characters;
use taverne::store::chats::Folder as Chats;
use taverne::store::data_dir::{DataDir, Kind};
use taverne::store::presets::folder::Folder;
use taverne::store::settings::file::{Settings, SettingsError};
use taverne::store::settings::quick_replies::{self as picked, CHAT_METADATA, Config};

/// The card the fixture chat belongs to.
pub const CARD: &str = "Ada";

/// The chat the commands run in.
pub const CHAT: &str = "Ada - 2026";

/// A set SillyTavern wrote that carries every key `QuickReply.toJSON` writes,
/// one reply with every trigger on and one with none, which the round-trip
/// test holds a write against.
pub const EVERY_FIELD: &str = include_str!("../quick_replies/Every Field.json");

/// A chat as SillyTavern writes one: the header line, a greeting and one
/// message from the user.
const FIXTURE: &str = concat!(
    r#"{"user_name":"User","character_name":"Ada","chat_metadata":{"integrity":"abc"}}"#,
    "\n",
    r#"{"name":"Ada","is_user":false,"is_system":false,"send_date":"2026-01-05T09:03:07.042Z","mes":"Hello there.","extra":{}}"#,
    "\n",
    r#"{"name":"User","is_user":true,"is_system":false,"send_date":"2026-01-05T09:04:11.500Z","mes":"Hello, Ada.","extra":{}}"#,
);

/// A data folder holding the fixture chat and whatever sets a test writes.
/// The folder goes when the scene drops.
pub struct Scene {
    root: PathBuf,
    state: Shared,
}

impl Scene {
    /// A scene whose data folder holds the card, the chat and no set.
    pub fn new(label: &str) -> Self {
        static MADE: AtomicU64 = AtomicU64::new(0);
        let turn = MADE.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("taverne-{}-{label}-{turn}", std::process::id()));
        drop(fs::remove_dir_all(&root));
        let data = root.join("data");
        fs::create_dir_all(&data).expect("a data folder");
        let data = DataDir::open(&data).expect("the data folder opens");
        let card = Card {
            name: CARD.to_owned(),
            ..Card::default()
        };
        Characters::new(data.clone())
            .create(&card, None)
            .expect("the card is written");
        let path = data
            .file(Kind::Chats, &[CARD, &format!("{CHAT}.jsonl")])
            .expect("a chat path");
        fs::create_dir_all(path.parent().expect("a chats folder")).expect("the folder is made");
        fs::write(&path, FIXTURE).expect("the fixture chat");
        Self {
            root,
            state: Shared::new(data, "http://127.0.0.1:1/api/v1"),
        }
    }

    /// The state the runs and the triggers reach the folder through.
    pub fn state(&self) -> &Shared {
        &self.state
    }

    /// The chat the runs belong to.
    pub fn site(&self) -> Site {
        Site {
            card: Some(CARD.to_owned()),
            chat: CHAT.to_owned(),
        }
    }

    /// Writes `text` as the set file `name`, as SillyTavern's own save would.
    pub fn wrote(&self, name: &str, text: &str) {
        let fields: Map<String, Json> = serde_json::from_str(text).expect("a set is a JSON object");
        Folder::new(self.state.data(), Kind::QuickReplies)
            .save(name, &fields)
            .expect("the set is written");
    }

    /// Writes a set holding one reply, under `label`, running `message`, with
    /// `fields` over the reply's own keys.
    pub fn holding(&self, name: &str, label: &str, message: &str, fields: Json) {
        let mut reply = json!({
            "id": 1,
            "label": label,
            "title": "",
            "message": message,
            "contextList": [],
            "preventAutoExecute": false,
            "isHidden": false,
        });
        for (key, value) in fields.as_object().expect("the fields are an object") {
            reply[key] = value.clone();
        }
        let set = json!({
            "version": 2,
            "name": name,
            "disableSend": false,
            "placeBeforeInput": false,
            "injectInput": false,
            "color": "transparent",
            "onlyBorderColor": false,
            "qrList": [reply],
            "idIndex": 1,
        });
        self.wrote(name, &set.to_string());
    }

    /// The text of the set file `name`.
    pub fn file(&self, name: &str) -> String {
        let path = self
            .state
            .data()
            .path(Kind::QuickReplies)
            .join(format!("{name}.json"));
        fs::read_to_string(&path).unwrap_or_else(|_| panic!("{} is there", path.display()))
    }

    /// Whether the folder holds a set of that name.
    pub fn has(&self, name: &str) -> bool {
        Folder::new(self.state.data(), Kind::QuickReplies)
            .names()
            .expect("the folder is readable")
            .contains(&name.to_owned())
    }

    /// Turns quick replies on, which every automatic run checks.
    pub fn enable(&self) {
        self.change(|settings| {
            let switches = picked::Switches {
                is_enabled: true,
                ..picked::switches(settings)
            };
            picked::set_switches(settings, switches);
        });
    }

    /// Writes the set list every chat shows.
    pub fn global(&self, names: &[&str]) {
        self.change(|settings| {
            picked::set_config(settings, &listed(names));
        });
    }

    /// Writes the set list the chat's character shows.
    pub fn for_character(&self, names: &[&str]) {
        self.change(|settings| {
            picked::set_character_config(settings, &format!("{CARD}.png"), &listed(names));
        });
    }

    /// Writes the set list this chat alone shows.
    pub fn for_chat(&self, names: &[&str]) {
        self.state
            .chats()
            .set_metadata(
                Chats::Card(CARD),
                CHAT,
                CHAT_METADATA,
                Some(listed(names).to_value()),
            )
            .expect("the chat's metadata is written");
    }

    /// Writes `chat` as a group chat, which lies in a folder of its own, and
    /// answers its name.
    pub fn group(&self, chat: &str) -> String {
        let path = self
            .state
            .data()
            .file(Kind::GroupChats, &[&format!("{chat}.jsonl")])
            .expect("a group chat path");
        fs::create_dir_all(path.parent().expect("a group chats folder"))
            .expect("the folder is made");
        fs::write(&path, FIXTURE).expect("the fixture chat");
        chat.to_owned()
    }

    /// The set lists as the settings and the chat now hold them: the global
    /// one, the chat's own and the character's.
    pub fn lists(&self) -> (Vec<String>, Vec<String>, Vec<String>) {
        let settings = self.settings();
        let chat = Config::from_value(self.metadata().get(CHAT_METADATA));
        (
            named(&picked::config(&settings)),
            named(&chat),
            named(&picked::character_config(&settings, &format!("{CARD}.png"))),
        )
    }

    /// Whether the global list shows the buttons of the set `name`.
    pub fn visible(&self, name: &str) -> Option<bool> {
        picked::config(&self.settings())
            .set_list
            .iter()
            .find(|link| link.set == name)
            .map(|link| link.is_visible)
    }

    /// Runs `script` in the chat and answers what it left in the pipe.
    pub fn pipe(&self, script: &str) -> String {
        self.run(script)
            .pipe
            .unwrap_or_else(|error| panic!("{script} should run: {error}"))
    }

    /// Runs `script` and answers why it stopped.
    pub fn failure(&self, script: &str) -> Error {
        self.run(script).pipe.expect_err("the script should fail")
    }

    /// Runs `script` against the scene's chat, saving its variables as the
    /// route does.
    pub fn run(&self, script: &str) -> Ran {
        let (out, mut events) = tokio::sync::mpsc::channel(256);
        let sink = Sink::new(out);
        let pipe = self.block(async {
            let mut session = Session::in_chat(&self.state, &self.site()).expect("the chat opens");
            let ended = session.script(script, &sink, Abort::default()).await;
            session.keep().expect("the variables are saved");
            ended
        });
        let mut sent = Vec::new();
        while let Ok(event) = events.try_recv() {
            sent.push(event);
        }
        Ran {
            pipe: pipe.map(|value| value.text()),
            events: sent,
        }
    }

    /// Waits for `work`, for a test that drives a trigger itself.
    pub fn block<F: Future>(&self, work: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime")
            .block_on(work)
    }

    /// The chat's own variables, as the file holds them.
    pub fn chat_vars(&self) -> Map<String, Json> {
        self.metadata()
            .get("variables")
            .and_then(Json::as_object)
            .cloned()
            .unwrap_or_default()
    }

    /// The variables every chat shares, as `settings.json` holds them.
    pub fn shared_vars(&self) -> Map<String, Json> {
        self.settings().variables().cloned().unwrap_or_default()
    }

    /// The chat's `chat_metadata`, as the file holds it.
    pub fn metadata(&self) -> Map<String, Json> {
        let text = fs::read_to_string(
            self.state
                .data()
                .file(Kind::Chats, &[CARD, &format!("{CHAT}.jsonl")])
                .expect("a chat path"),
        )
        .expect("the chat is readable");
        Chat::parse(&text)
            .header()
            .and_then(Header::metadata)
            .cloned()
            .unwrap_or_default()
    }

    fn settings(&self) -> Settings {
        Settings::read_or_new(self.state.data()).expect("the settings are readable")
    }

    fn change(&self, edit: impl FnOnce(&mut Settings)) {
        Settings::change(self.state.data(), |settings| {
            edit(settings);
            Ok::<(), SettingsError>(())
        })
        .expect("the settings are written");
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
    /// The text its `output` events carry, which is what `/echo` wrote.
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

fn listed(names: &[&str]) -> Config {
    let links: Vec<Json> = names
        .iter()
        .map(|name| json!({"set": name, "isVisible": true}))
        .collect();
    Config::from_value(Some(&json!({"setList": links})))
}

fn named(config: &Config) -> Vec<String> {
    config
        .set_list
        .iter()
        .map(|link| link.set.clone())
        .collect()
}

/// The value a JSON list of strings holds, for a command that answers one.
pub fn strings(text: &str) -> Vec<String> {
    serde_json::from_str(text).unwrap_or_else(|_| panic!("{text} is a JSON list"))
}

/// One field of the one reply of a set file.
pub fn field(scene: &Scene, set: &str, at: usize, key: &str) -> Json {
    let held: Json = serde_json::from_str(&scene.file(set)).expect("a set is JSON");
    held["qrList"][at][key].clone()
}

/// The value of a chat variable a trigger's run wrote.
pub fn wrote(scene: &Scene, name: &str) -> Option<Json> {
    scene.chat_vars().get(name).cloned()
}

/// A script value as a macro argument, for a run that passes arguments.
pub fn given(name: &str, value: &str) -> (String, Value) {
    (name.to_owned(), Value::Text(value.to_owned()))
}
