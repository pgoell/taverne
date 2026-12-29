//! What `settings.json` holds for translation under
//! `extension_settings.translate`, with the defaults of the `defaultSettings`
//! object in SillyTavern's `public/scripts/extensions/translate/index.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/translate/index.js>).

use std::sync::LazyLock;

use serde_json::{Map, Value, json};

use crate::store::settings::file::Settings as File;

/// Where `settings.json` keeps these settings, so that SillyTavern and
/// taverne read the same ones.
pub const AT: [&str; 2] = ["extension_settings", "translate"];

/// What is translated without being asked, SillyTavern's `autoModeOptions`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AutoMode {
    /// Nothing, until a message's own action asks for it.
    Off,
    /// Every reply as it arrives, `responses`.
    Replies,
    /// Everything the user sends, before it is saved, `inputs`.
    Inputs,
    /// Both of those.
    Both,
}

impl AutoMode {
    fn of(name: &str) -> Self {
        match name {
            "responses" => Self::Replies,
            "inputs" => Self::Inputs,
            "both" => Self::Both,
            _ => Self::Off,
        }
    }

    /// Whether a reply is translated as it arrives, without a click.
    pub fn translates_replies(self) -> bool {
        matches!(self, Self::Replies | Self::Both)
    }

    /// Whether user inputs are translated before being sent to the model.
    pub fn translates_inputs(self) -> bool {
        matches!(self, Self::Inputs | Self::Both)
    }
}

/// Which service translates, `extension_settings.translate.provider`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Provider {
    /// The keyless endpoint SillyTavern's `google-translate-api-x` calls.
    Google,
    /// A LibreTranslate server of the user's own, at the `libre_url` secret.
    Libre,
    /// DeepL, free or pro, with the `deepl` secret.
    DeepL,
    /// One of SillyTavern's other providers, which taverne cannot translate
    /// with yet: Lingva, DeepLX, Bing, Yandex and OneRing.
    Other(String),
}

impl Provider {
    fn of(name: &str) -> Self {
        match name {
            "google" => Self::Google,
            "libre" => Self::Libre,
            "deepl" => Self::DeepL,
            other => Self::Other(other.to_owned()),
        }
    }
}

/// The translation settings, each one `settings.json` leaves out at
/// SillyTavern's default.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub provider: Provider,
    /// `target_language`: what a message is translated into.
    pub target: String,
    /// `internal_language`: what the user's own text is translated into
    /// before it is sent to the model.
    pub internal: String,
    pub auto_mode: AutoMode,
    /// `deepl_endpoint`: whether DeepL's paid API answers rather than the
    /// free one.
    pub deepl_pro: bool,
}

/// Every key taverne reads from `extension_settings.translate`, at the value
/// SillyTavern's `defaultSettings` starts it at.
static DEFAULTS: LazyLock<Map<String, Value>> = LazyLock::new(|| {
    let defaults = json!({
        "target_language": "en",
        "internal_language": "en",
        "provider": "google",
        "auto_mode": "none",
        "deepl_endpoint": "free",
    });
    match defaults {
        Value::Object(map) => map,
        _ => Map::new(),
    }
});

impl Settings {
    /// The settings `settings` holds, each one it leaves out at SillyTavern's
    /// default.
    pub fn read(settings: &File) -> Self {
        let held = view(settings);
        let text = |key: &str| {
            held.get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        Self {
            provider: Provider::of(&text("provider")),
            target: text("target_language"),
            internal: text("internal_language"),
            auto_mode: AutoMode::of(&text("auto_mode")),
            deepl_pro: text("deepl_endpoint") == "pro",
        }
    }
}

/// Every key taverne reads, as `settings` holds it or at its default. A value
/// of another type than its default reads as the default, so a file another
/// program wrote cannot make a setting unreadable.
pub fn view(settings: &File) -> Map<String, Value> {
    static EMPTY: LazyLock<Map<String, Value>> = LazyLock::new(Map::new);
    let held = settings
        .at(&AT)
        .and_then(Value::as_object)
        .unwrap_or(&EMPTY);
    DEFAULTS
        .iter()
        .map(|(key, default)| {
            let found = held.get(key).filter(|value| value.is_string()).cloned();
            (key.clone(), found.unwrap_or_else(|| default.clone()))
        })
        .collect()
}
