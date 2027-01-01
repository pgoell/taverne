//! What `settings.json` holds for the vector storage under
//! `extension_settings.vectors`, with the defaults of the `settings` object in
//! SillyTavern's `public/scripts/extensions/vectors/index.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/vectors/index.js>).

use std::sync::LazyLock;

use serde_json::{Map, Value, json};

use crate::prompt::injection::prompts::Place;
use crate::store::settings::file::Settings as File;
use crate::store::settings::personas::Role;

/// Who embeds the texts: the settings' `source` and the model it names.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Source {
    /// OpenRouter, with the OpenRouter key: `openrouter_model`.
    OpenRouter { model: String },
    /// OpenAI's `openai_model`, sent to `alt_endpoint_url` when
    /// `use_alt_endpoint` is set. Only `https://api.openai.com` gets the key.
    OpenAi { model: String, url: Option<String> },
    /// A vLLM server or any other that speaks OpenAI's embeddings API, at
    /// `alt_endpoint_url`: `vllm_model`.
    Vllm { model: String, url: String },
    /// A source taverne cannot embed with, `transformers` among them, which
    /// runs a model inside SillyTavern's own server.
    Other(String),
}

impl Source {
    /// What the store keeps this source's embeddings under, so that those of
    /// two models never meet in one query.
    pub fn space(&self) -> String {
        match self {
            Self::OpenRouter { model } => format!("openrouter:{model}"),
            Self::OpenAi { model, .. } => format!("openai:{model}"),
            Self::Vllm { model, url } => format!("vllm:{url}:{model}"),
            Self::Other(name) => name.clone(),
        }
    }
}

/// Chat memory: old messages brought back into the prompt by meaning.
#[derive(Clone, Debug, PartialEq)]
pub struct Chats {
    /// `template`: the text the messages go into, at `{{text}}`.
    pub template: String,
    /// Where the memory goes. Its role is always the system's, because
    /// `rearrangeChat` raises it without one.
    pub place: Place,
    pub depth: i64,
    /// `keep_hidden`: whether hidden messages are embedded too, so that a
    /// query can bring them back.
    pub keep_hidden: bool,
    /// `protect`: how many of the newest messages are never brought back,
    /// because they are in the prompt anyway.
    pub protect: usize,
    /// `insert`: how many messages a query brings back at most.
    pub insert: usize,
    /// `message_chunk_size`: how long a chunk of a message is, in characters,
    /// or zero to embed each message whole.
    pub chunk_size: usize,
}

/// The Data Bank: the chunks of its files that match the chat.
#[derive(Clone, Debug, PartialEq)]
pub struct Files {
    /// `size_threshold_db`: a file this many kilobytes or smaller is embedded
    /// whole.
    pub size_threshold: usize,
    /// `chunk_size_db`.
    pub chunk_size: usize,
    /// `chunk_count_db`: how many chunks a query brings back at most, over
    /// every file.
    pub chunk_count: usize,
    /// `overlap_percent_db`.
    pub overlap_percent: usize,
    /// `file_template_db`.
    pub template: String,
    pub place: Place,
    pub depth: i64,
    pub role: Role,
    /// `only_custom_boundary`.
    pub only_forced: bool,
}

impl Files {
    /// How the Data Bank's files are chunked and queried, whether or not
    /// `enabled_files` is on, because SillyTavern's own `/db-ingest` and
    /// `/db-search` work with the switch off.
    pub fn read(settings: &File) -> Self {
        let read = Read(held(settings));
        Self {
            size_threshold: read.count("size_threshold_db"),
            chunk_size: read.count("chunk_size_db"),
            chunk_count: read.count("chunk_count_db"),
            overlap_percent: read.count("overlap_percent_db"),
            template: read.text("file_template_db"),
            place: Place::of(read.whole("file_position_db")),
            depth: read.whole("file_depth_db"),
            role: Role::of(read.whole("file_depth_role_db")),
            only_forced: read.switch("only_custom_boundary"),
        }
    }
}

/// Vectorized world info: entries activated by meaning rather than by a key.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Lore {
    /// `enabled_for_all`: whether every entry is weighed, not only the ones
    /// marked `vectorized`.
    pub every_entry: bool,
    /// `max_entries`.
    pub max_entries: usize,
}

/// The vector storage settings. A part that is switched off is `None`.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub source: Source,
    /// `query`: how many of the newest messages the query is made of.
    pub query: usize,
    /// `score_threshold`: how close an item has to come to be brought back.
    pub score_threshold: f32,
    /// `force_chunk_delimiter`.
    pub forced_delimiter: String,
    /// `enabled_chats`.
    pub chats: Option<Chats>,
    /// `enabled_files`.
    pub files: Option<Files>,
    /// `enabled_world_info`.
    pub lore: Option<Lore>,
}

/// Every key taverne reads from `extension_settings.vectors`, at the value
/// SillyTavern's `settings` object starts it at.
static DEFAULTS: LazyLock<Map<String, Value>> = LazyLock::new(|| {
    let defaults = json!({
        "source": "transformers",
        "alt_endpoint_url": "",
        "use_alt_endpoint": false,
        "openai_model": "text-embedding-ada-002",
        "openrouter_model": "openai/text-embedding-3-large",
        "vllm_model": "",
        "force_chunk_delimiter": "",
        "enabled_chats": false,
        "keep_hidden": false,
        "template": "Past events:\n{{text}}",
        "depth": 2,
        "position": 0,
        "protect": 5,
        "insert": 3,
        "query": 2,
        "message_chunk_size": 400,
        "score_threshold": 0.25,
        "enabled_files": false,
        "only_custom_boundary": false,
        "size_threshold_db": 5,
        "chunk_size_db": 2500,
        "chunk_count_db": 5,
        "overlap_percent_db": 0,
        "file_template_db": "Related information:\n{{text}}",
        "file_position_db": 0,
        "file_depth_db": 4,
        "file_depth_role_db": 0,
        "enabled_world_info": false,
        "enabled_for_all": false,
        "max_entries": 5,
    });
    match defaults {
        Value::Object(map) => map,
        _ => Map::new(),
    }
});

impl Settings {
    /// The vector settings `settings` holds, each one it leaves out at
    /// SillyTavern's default.
    pub fn read(settings: &File) -> Self {
        let read = Read(held(settings));
        Self {
            source: read.source(),
            query: read.count("query"),
            score_threshold: read.number("score_threshold") as f32,
            forced_delimiter: read.text("force_chunk_delimiter"),
            chats: read.switch("enabled_chats").then(|| Chats {
                template: read.text("template"),
                place: Place::of(read.whole("position")),
                depth: read.whole("depth"),
                keep_hidden: read.switch("keep_hidden"),
                protect: read.count("protect"),
                insert: read.count("insert"),
                chunk_size: read.count("message_chunk_size"),
            }),
            files: read.switch("enabled_files").then(|| Files::read(settings)),
            lore: read.switch("enabled_world_info").then(|| Lore {
                every_entry: read.switch("enabled_for_all"),
                max_entries: read.count("max_entries"),
            }),
        }
    }

    /// Whether any part is switched on.
    pub fn enabled(&self) -> bool {
        self.chats.is_some() || self.files.is_some() || self.lore.is_some()
    }
}

/// Every key taverne reads, as `settings` holds it or at its default, each of
/// the type its default has: a number kept as text reads as the number, and a
/// value of another type reads as the default.
pub fn view(settings: &File) -> Map<String, Value> {
    let held = held(settings);
    DEFAULTS
        .iter()
        .map(|(key, default)| {
            let found = held.get(key);
            let value = match default {
                Value::Bool(_) => found.filter(|value| value.is_boolean()).cloned(),
                Value::String(_) => found.filter(|value| value.is_string()).cloned(),
                Value::Number(number) if number.is_f64() => {
                    found.and_then(self::number).map(Value::from)
                }
                Value::Number(_) => found
                    .and_then(self::number)
                    .map(|found| Value::from(found as i64)),
                _ => None,
            };
            (key.clone(), value.unwrap_or_else(|| default.clone()))
        })
        .collect()
}

fn held(settings: &File) -> &Map<String, Value> {
    static EMPTY: LazyLock<Map<String, Value>> = LazyLock::new(Map::new);
    settings
        .at(&["extension_settings", "vectors"])
        .and_then(Value::as_object)
        .unwrap_or(&EMPTY)
}

struct Read<'a>(&'a Map<String, Value>);

impl Read<'_> {
    fn source(&self) -> Source {
        let alternative = self
            .switch("use_alt_endpoint")
            .then(|| self.text("alt_endpoint_url"))
            .filter(|url| !url.is_empty());
        match self.text("source").as_str() {
            "openrouter" => Source::OpenRouter {
                model: self.text("openrouter_model"),
            },
            "openai" => Source::OpenAi {
                model: self.text("openai_model"),
                url: alternative,
            },
            "vllm" => Source::Vllm {
                model: self.text("vllm_model"),
                url: self.text("alt_endpoint_url"),
            },
            other => Source::Other(other.to_owned()),
        }
    }

    fn get(&self, key: &str) -> Option<&Value> {
        self.0.get(key)
    }

    fn default(key: &str) -> &'static Value {
        DEFAULTS.get(key).unwrap_or(&Value::Null)
    }

    fn switch(&self, key: &str) -> bool {
        self.get(key)
            .and_then(Value::as_bool)
            .or_else(|| Self::default(key).as_bool())
            .unwrap_or(false)
    }

    fn text(&self, key: &str) -> String {
        self.get(key)
            .and_then(Value::as_str)
            .or_else(|| Self::default(key).as_str())
            .unwrap_or_default()
            .to_owned()
    }

    fn number(&self, key: &str) -> f64 {
        self.get(key)
            .and_then(number)
            .or_else(|| Self::default(key).as_f64())
            .unwrap_or_default()
    }

    fn whole(&self, key: &str) -> i64 {
        self.number(key) as i64
    }

    fn count(&self, key: &str) -> usize {
        usize::try_from(self.whole(key)).unwrap_or_default()
    }
}

/// A number the settings hold either as a number or as the text of one, which
/// is how SillyTavern's sliders sometimes save them.
fn number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str().and_then(|text| text.trim().parse().ok()))
}
