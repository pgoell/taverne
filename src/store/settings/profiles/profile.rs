use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use utoipa::ToSchema;

use crate::store::settings::file::Settings;
use crate::store::settings::secrets;

/// Where SillyTavern's connection manager extension keeps its profiles and
/// which one is selected, as
/// `public/scripts/extensions/connection-manager/index.js` reads them.
const PROFILES: [&str; 3] = ["extension_settings", "connectionManager", "profiles"];
const SELECTED: [&str; 3] = ["extension_settings", "connectionManager", "selectedProfile"];

/// Which kind of API a profile connects to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[schema(as = profiles::Mode)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Chat completion.
    #[default]
    Cc,
    /// Text completion.
    Tc,
}

impl Mode {
    /// Which kind of API the settings connect to now, by their `main_api`.
    /// A folder that names none reads as text completion, which is what
    /// SillyTavern's own `main_api` starts as.
    pub fn in_force(settings: &Settings) -> Self {
        match settings.at(&["main_api"]).and_then(Value::as_str) {
            Some("openai") => Self::Cc,
            _ => Self::Tc,
        }
    }
}

/// A connection profile, as the connection manager writes it: a provider,
/// model, preset and templates under one name. Each setting is the value of
/// the slash command it is named after, and one left out is not touched when
/// the profile is applied. A key this version of taverne does not know is kept
/// as it was.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, ToSchema)]
#[schema(as = profiles::Profile)]
pub struct Profile {
    /// Given by the server when the profile is made.
    #[serde(default)]
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub mode: Mode,
    /// The settings the profile leaves out, by key.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exclude: Vec<String>,
    /// The provider: the `chat_completion_source` of a chat completion
    /// profile, such as `openrouter` or `claude`; the server type of a text
    /// completion one, such as `vllm` or `koboldcpp`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api: Option<String>,
    /// The chat completion or text completion preset, by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    /// The server's address, for a provider the user runs or picks.
    #[serde(default, rename = "api-url", skip_serializing_if = "Option::is_none")]
    pub api_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The reverse proxy preset, by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxy: Option<String>,
    /// The system prompt, by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sysprompt: Option<String>,
    /// Whether the system prompt is used, `true` or `false`.
    #[serde(
        default,
        rename = "sysprompt-state",
        skip_serializing_if = "Option::is_none"
    )]
    pub sysprompt_state: Option<String>,
    /// The instruct template, by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instruct: Option<String>,
    /// The context template, by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    /// Whether instruct mode is on, `true` or `false`.
    #[serde(
        default,
        rename = "instruct-state",
        skip_serializing_if = "Option::is_none"
    )]
    pub instruct_state: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokenizer: Option<String>,
    /// The custom stopping strings, as the JSON list SillyTavern keeps them in.
    #[serde(
        default,
        rename = "stop-strings",
        skip_serializing_if = "Option::is_none"
    )]
    pub stop_strings: Option<String>,
    #[serde(
        default,
        rename = "start-reply-with",
        skip_serializing_if = "Option::is_none"
    )]
    pub start_reply_with: Option<String>,
    /// The reasoning template, by name.
    #[serde(
        default,
        rename = "reasoning-template",
        skip_serializing_if = "Option::is_none"
    )]
    pub reasoning_template: Option<String>,
    #[serde(
        default,
        rename = "prompt-post-processing",
        skip_serializing_if = "Option::is_none"
    )]
    pub prompt_post_processing: Option<String>,
    /// The id of the provider's key in `secrets.json`, never the key.
    #[serde(default, rename = "secret-id", skip_serializing_if = "Option::is_none")]
    pub secret_id: Option<String>,
    #[serde(
        default,
        rename = "regex-preset",
        skip_serializing_if = "Option::is_none"
    )]
    pub regex_preset: Option<String>,
    #[serde(flatten)]
    #[schema(ignore)]
    pub other: Map<String, Value>,
}

impl Profile {
    /// The profile without the settings its `exclude` names.
    #[must_use]
    pub fn included(&self) -> Self {
        let mut kept = self.clone();
        for key in &self.exclude {
            let field = match key.as_str() {
                "api" => &mut kept.api,
                "preset" => &mut kept.preset,
                "api-url" => &mut kept.api_url,
                "model" => &mut kept.model,
                "proxy" => &mut kept.proxy,
                "sysprompt" => &mut kept.sysprompt,
                "sysprompt-state" => &mut kept.sysprompt_state,
                "instruct" => &mut kept.instruct,
                "context" => &mut kept.context,
                "instruct-state" => &mut kept.instruct_state,
                "tokenizer" => &mut kept.tokenizer,
                "stop-strings" => &mut kept.stop_strings,
                "start-reply-with" => &mut kept.start_reply_with,
                "reasoning-template" => &mut kept.reasoning_template,
                "prompt-post-processing" => &mut kept.prompt_post_processing,
                "secret-id" => &mut kept.secret_id,
                "regex-preset" => &mut kept.regex_preset,
                _ => continue,
            };
            *field = None;
        }
        kept
    }
}

/// The connection profiles the settings hold.
pub struct Profiles;

impl Profiles {
    /// Every profile, in the order the settings list them. An entry that is
    /// no profile is left out.
    pub fn list(settings: &Settings) -> Vec<Profile> {
        settings
            .at(&PROFILES)
            .and_then(Value::as_array)
            .map(|entries| {
                entries
                    .iter()
                    .filter_map(|entry| serde_json::from_value(entry.clone()).ok())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The profile `id`, if the settings hold it.
    pub fn get(settings: &Settings, id: &str) -> Option<Profile> {
        Self::list(settings)
            .into_iter()
            .find(|profile| profile.id == id)
    }

    /// The id of the profile applied last, if it is still there.
    pub fn selected(settings: &Settings) -> Option<String> {
        let id = settings.at(&SELECTED)?.as_str()?;
        Self::get(settings, id).map(|profile| profile.id)
    }

    /// Marks the profile `id` as the one applied, or none.
    pub fn select(settings: &mut Settings, id: Option<&str>) {
        settings.set(&SELECTED, id.map_or(Value::Null, Value::from));
    }

    /// Adds `profile` under a new id and answers it as kept.
    pub fn add(settings: &mut Settings, mut profile: Profile) -> Profile {
        profile.id = secrets::id();
        let mut entries = Self::entries(settings);
        entries.push(Self::value(&profile));
        settings.set(&PROFILES, Value::Array(entries));
        profile
    }

    /// Puts `profile` in the place of the one with its id. Answers whether
    /// there was one.
    pub fn replace(settings: &mut Settings, profile: &Profile) -> bool {
        let mut entries = Self::entries(settings);
        let Some(at) = entries
            .iter()
            .position(|entry| entry["id"] == profile.id.as_str())
        else {
            return false;
        };
        entries[at] = Self::value(profile);
        settings.set(&PROFILES, Value::Array(entries));
        true
    }

    /// Takes the profile `id` out, and unselects it when it was selected.
    /// Answers whether there was one.
    pub fn remove(settings: &mut Settings, id: &str) -> bool {
        let mut entries = Self::entries(settings);
        let Some(at) = entries.iter().position(|entry| entry["id"] == id) else {
            return false;
        };
        entries.remove(at);
        settings.set(&PROFILES, Value::Array(entries));
        if settings.at(&SELECTED).and_then(Value::as_str) == Some(id) {
            Self::select(settings, None);
        }
        true
    }

    fn entries(settings: &Settings) -> Vec<Value> {
        settings
            .at(&PROFILES)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    }

    fn value(profile: &Profile) -> Value {
        serde_json::to_value(profile).expect("a profile serializes")
    }
}
