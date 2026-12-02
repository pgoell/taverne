use serde_json::Value;

use crate::store::settings::file::Settings;
use crate::store::settings::profiles::profile::Mode;
use crate::store::settings::secrets::Service;

const MAIN_API: [&str; 1] = ["main_api"];
const OAI: &str = "oai_settings";
const SOURCE: [&str; 2] = [OAI, "chat_completion_source"];
const TEXTGEN: &str = "textgenerationwebui_settings";
const TC_TYPE: [&str; 2] = [TEXTGEN, "type"];

/// The `main_api` of a chat completion connection.
const CHAT_COMPLETION: &str = "openai";
/// The `main_api` of a text completion connection to any server but the
/// three SillyTavern keeps apart.
const TEXT_COMPLETION: &str = "textgenerationwebui";
/// The text completion servers SillyTavern 1.19.0 offers, `textgen_types` of
/// `public/scripts/textgen-settings.js`
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/textgen-settings.js>).
const TEXT_TYPES: [&str; 15] = [
    "ooba",
    "mancer",
    "vllm",
    "aphrodite",
    "tabby",
    "koboldcpp",
    "togetherai",
    "llamacpp",
    "ollama",
    "infermaticai",
    "dreamgen",
    "openrouter",
    "featherless",
    "huggingface",
    "generic",
];

const KOBOLD: &str = "kobold";
const HORDE: &str = "koboldhorde";
const NOVEL: &str = "novel";

/// Where a profile's `api` points the settings. A profile holds what
/// SillyTavern's `/api` command takes, a key of `CONNECT_API_MAP` in
/// `public/scripts/slash-commands.js`, which is the chat completion source or
/// the text completion type for most providers and an alias of its own for a
/// few.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// One of the APIs SillyTavern keeps apart from text completion, by its
    /// `main_api`: `kobold`, `koboldhorde` or `novel`.
    Own(&'static str),
    /// A chat completion source, such as `openrouter` or `makersuite`.
    Chat(String),
    /// A text completion server type, such as `vllm` or `openrouter`.
    Text(String),
}

impl Target {
    /// Where `api` points, read as `mode` asks when `CONNECT_API_MAP` gives
    /// it no entry of its own.
    pub fn of(api: &str, mode: Mode) -> Self {
        match api {
            KOBOLD => Self::Own(KOBOLD),
            "horde" | HORDE => Self::Own(HORDE),
            NOVEL => Self::Own(NOVEL),
            "kcpp" => Self::Text("koboldcpp".to_owned()),
            "openrouter-text" => Self::Text("openrouter".to_owned()),
            "oai" => Self::Chat("openai".to_owned()),
            "google" => Self::Chat("makersuite".to_owned()),
            api if mode == Mode::Cc => Self::Chat(api.to_owned()),
            api => Self::Text(api.to_owned()),
        }
    }

    /// Where `/api name` points, as SillyTavern's `CONNECT_API_MAP` resolves
    /// a name: the entries the map writes out, then a text completion type,
    /// then a chat completion source. `None` for a name in neither list,
    /// which `/api` turns down.
    ///
    /// The order is the map's own: it fills in `textgen_types` before
    /// `chat_completion_sources` and keeps the entry already there, so a name
    /// both lists, such as `openrouter`, is the text completion type unless
    /// the map names it itself.
    pub fn named(api: &str) -> Option<Self> {
        match api {
            KOBOLD => Some(Self::Own(KOBOLD)),
            "horde" | HORDE => Some(Self::Own(HORDE)),
            NOVEL => Some(Self::Own(NOVEL)),
            "koboldcpp" | "kcpp" => Some(Self::Text("koboldcpp".to_owned())),
            "openai" | "oai" => Some(Self::Chat("openai".to_owned())),
            "google" => Some(Self::Chat("makersuite".to_owned())),
            "openrouter" => Some(Self::Chat("openrouter".to_owned())),
            "openrouter-text" => Some(Self::Text("openrouter".to_owned())),
            api if TEXT_TYPES.contains(&api) => Some(Self::Text(api.to_owned())),
            api => Service::from_slug(api).map(|_| Self::Chat(api.to_owned())),
        }
    }

    /// Where the settings point now, in whichever mode they are in, which is
    /// what `/api`, `/model` and `/api-url` work on.
    pub fn in_force(settings: &Settings) -> Option<Self> {
        Self::current(settings, Mode::in_force(settings))
    }

    /// Puts this connection in the settings: the `main_api` that selects it,
    /// and the chat completion source or text completion type under it.
    pub fn select(&self, settings: &mut Settings) {
        settings.set(&MAIN_API, Value::from(self.main_api()));
        match self {
            Self::Own(_) => {}
            Self::Chat(source) => settings.set(&SOURCE, Value::from(source.as_str())),
            Self::Text(kind) => settings.set(&TC_TYPE, Value::from(kind.as_str())),
        }
    }

    /// Where the settings point now for `mode`.
    pub fn current(settings: &Settings, mode: Mode) -> Option<Self> {
        let text = |path: &[&str]| settings.at(path).and_then(Value::as_str).map(str::to_owned);
        match (mode, text(&MAIN_API).as_deref()) {
            (Mode::Cc, _) => text(&SOURCE).map(Self::Chat),
            (Mode::Tc, Some(KOBOLD)) => Some(Self::Own(KOBOLD)),
            (Mode::Tc, Some(HORDE)) => Some(Self::Own(HORDE)),
            (Mode::Tc, Some(NOVEL)) => Some(Self::Own(NOVEL)),
            (Mode::Tc, _) => text(&TC_TYPE).map(Self::Text),
        }
    }

    /// The `api` a profile names this by, which `/api` takes back.
    pub fn api(&self) -> String {
        match self {
            Self::Own(HORDE) => "horde".to_owned(),
            Self::Own(main) => (*main).to_owned(),
            Self::Text(kind) if kind == "openrouter" => "openrouter-text".to_owned(),
            Self::Chat(name) | Self::Text(name) => name.clone(),
        }
    }

    /// The `main_api` of `mode` when no provider is named.
    pub fn main_api_of(mode: Mode) -> &'static str {
        match mode {
            Mode::Cc => CHAT_COMPLETION,
            Mode::Tc => TEXT_COMPLETION,
        }
    }

    /// The `main_api` that selects it.
    pub fn main_api(&self) -> &'static str {
        match self {
            Self::Own(main) => main,
            Self::Chat(_) => CHAT_COMPLETION,
            Self::Text(_) => TEXT_COMPLETION,
        }
    }

    /// Where the settings keep this connection's model, or `None` for one
    /// whose model SillyTavern keeps in a preset of its own: KoboldAI, the
    /// Horde and NovelAI.
    pub fn model_path(&self) -> Option<Vec<String>> {
        match self {
            Self::Own(_) => None,
            Self::Chat(source) => Some(vec![OAI.to_owned(), chat_model_key(source)]),
            Self::Text(kind) => Some(vec![TEXTGEN.to_owned(), text_model_key(kind)]),
        }
    }

    /// Where the settings keep this connection's server address, or `None`
    /// for one that has none to set: a chat completion source other than the
    /// user's own, and the three APIs apart from text completion.
    pub fn url_path(&self) -> Option<Vec<String>> {
        match self {
            Self::Own(_) => None,
            Self::Chat(source) => (source == Service::Custom.slug())
                .then(|| vec![OAI.to_owned(), "custom_url".to_owned()]),
            Self::Text(kind) => Some(vec![
                TEXTGEN.to_owned(),
                "server_urls".to_owned(),
                kind.clone(),
            ]),
        }
    }

    /// The provider whose key it is sent with, if `secrets.json` keeps keys
    /// for it.
    pub fn service(&self) -> Option<Service> {
        match self {
            Self::Own(HORDE) => Some(Service::Horde),
            Self::Own(NOVEL) => Some(Service::NovelAi),
            Self::Own(_) => None,
            Self::Chat(name) | Self::Text(name) => Service::from_slug(name),
        }
    }
}

/// The `textgenerationwebui_settings` key a text completion server keeps its
/// model under, `{type}_model` but for text-generation-webui's, whose model
/// SillyTavern reads from `custom_model` (`getTextGenModel` of
/// `public/scripts/textgen-settings.js`,
/// <https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/textgen-settings.js>).
pub fn text_model_key(kind: &str) -> String {
    match kind {
        "ooba" => "custom_model".to_owned(),
        kind => format!("{kind}_model"),
    }
}

/// The `oai_settings` key a chat completion source keeps its model under,
/// `{source}_model` but for Google AI Studio's, whose key SillyTavern named
/// after the company rather than the source.
fn chat_model_key(source: &str) -> String {
    match source {
        "makersuite" => "google_model".to_owned(),
        source => format!("{source}_model"),
    }
}
