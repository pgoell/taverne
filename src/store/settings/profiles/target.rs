use serde_json::Value;

use crate::store::settings::file::Settings;
use crate::store::settings::profiles::profile::Mode;
use crate::store::settings::secrets::Service;

const MAIN_API: [&str; 1] = ["main_api"];
const SOURCE: [&str; 2] = ["oai_settings", "chat_completion_source"];
const TC_TYPE: [&str; 2] = ["textgenerationwebui_settings", "type"];

/// The `main_api` of a chat completion connection.
const CHAT_COMPLETION: &str = "openai";
/// The `main_api` of a text completion connection to any server but the
/// three SillyTavern keeps apart.
const TEXT_COMPLETION: &str = "textgenerationwebui";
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
