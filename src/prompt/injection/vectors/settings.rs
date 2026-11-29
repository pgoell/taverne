//! What `settings.json` holds for the vector storage under
//! `extension_settings.vectors`, with the defaults of the `settings` object in
//! SillyTavern's `public/scripts/extensions/vectors/index.js`, and the files
//! of the Data Bank, which SillyTavern's `getDataBankAttachments` in
//! `public/scripts/chats.js` reads from the settings and the chat
//! (<https://github.com/SillyTavern/SillyTavern/tree/release/public/scripts>).

use serde_json::{Map, Value};

use crate::prompt::injection::prompts::Place;
use crate::store::settings::file::Settings as File;
use crate::store::settings::personas::Role;

/// `openai_model`'s default.
const OPENAI_MODEL: &str = "text-embedding-ada-002";

/// `openrouter_model`'s default.
const OPENROUTER_MODEL: &str = "openai/text-embedding-3-large";

/// Who embeds the texts: the settings' `source` and the model it names.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Source {
    /// OpenRouter, with the OpenRouter key: `openrouter_model`.
    OpenRouter { model: String },
    /// OpenAI, with its key: `openai_model`, sent to `alt_endpoint_url` when
    /// `use_alt_endpoint` is set.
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

impl Settings {
    /// The vector settings `settings` holds, each one it leaves out at
    /// SillyTavern's default.
    pub fn read(settings: &File) -> Self {
        let empty = Map::new();
        let held = settings
            .at(&["extension_settings", "vectors"])
            .and_then(Value::as_object)
            .unwrap_or(&empty);
        let read = Read(held);
        Self {
            source: read.source(),
            query: read.count("query", 2),
            score_threshold: read.number("score_threshold", 0.25),
            forced_delimiter: read.text("force_chunk_delimiter", ""),
            chats: read.switch("enabled_chats").then(|| Chats {
                template: read.text("template", "Past events:\n{{text}}"),
                place: Place::of(read.whole("position", 0)),
                depth: read.whole("depth", 2),
                keep_hidden: read.switch("keep_hidden"),
                protect: read.count("protect", 5),
                insert: read.count("insert", 3),
                chunk_size: read.count("message_chunk_size", 400),
            }),
            files: read.switch("enabled_files").then(|| Files {
                size_threshold: read.count("size_threshold_db", 5),
                chunk_size: read.count("chunk_size_db", 2500),
                chunk_count: read.count("chunk_count_db", 5),
                overlap_percent: read.count("overlap_percent_db", 0),
                template: read.text("file_template_db", "Related information:\n{{text}}"),
                place: Place::of(read.whole("file_position_db", 0)),
                depth: read.whole("file_depth_db", 4),
                role: Role::of(read.whole("file_depth_role_db", 0)),
                only_forced: read.switch("only_custom_boundary"),
            }),
            lore: read.switch("enabled_world_info").then(|| Lore {
                every_entry: read.switch("enabled_for_all"),
                max_entries: read.count("max_entries", 5),
            }),
        }
    }

    /// Whether any part is switched on.
    pub fn enabled(&self) -> bool {
        self.chats.is_some() || self.files.is_some() || self.lore.is_some()
    }
}

struct Read<'a>(&'a Map<String, Value>);

impl Read<'_> {
    fn source(&self) -> Source {
        let alternative = self
            .switch("use_alt_endpoint")
            .then(|| self.text("alt_endpoint_url", ""))
            .filter(|url| !url.is_empty());
        match self.text("source", "transformers").as_str() {
            "openrouter" => Source::OpenRouter {
                model: self.text("openrouter_model", OPENROUTER_MODEL),
            },
            "openai" => Source::OpenAi {
                model: self.text("openai_model", OPENAI_MODEL),
                url: alternative,
            },
            "vllm" => Source::Vllm {
                model: self.text("vllm_model", ""),
                url: self.text("alt_endpoint_url", ""),
            },
            other => Source::Other(other.to_owned()),
        }
    }

    fn switch(&self, key: &str) -> bool {
        self.0.get(key).and_then(Value::as_bool).unwrap_or(false)
    }

    fn text(&self, key: &str, default: &str) -> String {
        self.0
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or(default)
            .to_owned()
    }

    fn number(&self, key: &str, default: f32) -> f32 {
        self.0
            .get(key)
            .and_then(number)
            .map_or(default, |found| found as f32)
    }

    fn whole(&self, key: &str, default: i64) -> i64 {
        self.0
            .get(key)
            .and_then(number)
            .map_or(default, |found| found as i64)
    }

    fn count(&self, key: &str, default: usize) -> usize {
        usize::try_from(self.whole(key, i64::try_from(default).unwrap_or(i64::MAX)))
            .unwrap_or_default()
    }
}

/// A number the settings hold either as a number or as the text of one, which
/// is how SillyTavern's sliders sometimes save them.
fn number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str().and_then(|text| text.trim().parse().ok()))
}

/// One file of the Data Bank: an entry of `extension_settings.attachments`,
/// `extension_settings.character_attachments[avatar]` or the chat's
/// `chat_metadata.attachments`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BankFile {
    /// Where the file is stored, `/user/files/<name>`.
    pub url: String,
    pub name: String,
    /// Its length in bytes, as the entry records it.
    pub size: usize,
}

/// The files of the Data Bank a chat with the card `avatar` draws on: the
/// global ones, the character's and the chat's, without the ones
/// `extension_settings.disabled_attachments` switches off.
pub fn data_bank(
    settings: &File,
    avatar: &str,
    metadata: Option<&Map<String, Value>>,
) -> Vec<BankFile> {
    let disabled: Vec<&str> = settings
        .at(&["extension_settings", "disabled_attachments"])
        .and_then(Value::as_array)
        .map(|urls| urls.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let lists = [
        settings.at(&["extension_settings", "attachments"]),
        settings.at(&["extension_settings", "character_attachments", avatar]),
        metadata.and_then(|metadata| metadata.get("attachments")),
    ];
    lists
        .into_iter()
        .flatten()
        .filter_map(Value::as_array)
        .flatten()
        .filter_map(|entry| {
            Some(BankFile {
                url: entry.get("url")?.as_str()?.to_owned(),
                name: entry
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                size: entry
                    .get("size")
                    .and_then(Value::as_u64)
                    .and_then(|size| usize::try_from(size).ok())
                    .unwrap_or_default(),
            })
        })
        .filter(|file| !disabled.contains(&file.url.as_str()))
        .collect()
}
