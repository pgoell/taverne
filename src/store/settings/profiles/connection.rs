use serde_json::{Map, Value};

use crate::store::data_dir::{DataDir, Kind};
use crate::store::presets::folder::Folder;
use crate::store::settings::file::Settings;
use crate::store::settings::profiles::profile::{Mode, Profile, Profiles};
use crate::store::settings::secrets::{Secrets, Service};

const MAIN_API: [&str; 1] = ["main_api"];
const SOURCE: [&str; 2] = ["oai_settings", "chat_completion_source"];
const CC_PRESET: [&str; 2] = ["oai_settings", "preset_settings_openai"];
const CUSTOM_URL: [&str; 2] = ["oai_settings", "custom_url"];
const POST_PROCESSING: [&str; 2] = ["oai_settings", "custom_prompt_post_processing"];
const TEXTGEN: &str = "textgenerationwebui_settings";
const TC_TYPE: [&str; 2] = [TEXTGEN, "type"];
const TC_PRESET: [&str; 2] = [TEXTGEN, "preset"];
const POWER_USER: &str = "power_user";

/// The `main_api` of a chat completion connection.
const CHAT_COMPLETION: &str = "openai";
/// The `main_api` of a text completion connection to any server but the three
/// SillyTavern keeps apart.
const TEXT_COMPLETION: &str = "textgenerationwebui";
const OWN_MAIN_API: [&str; 3] = ["kobold", "koboldhorde", "novel"];

/// What applying a profile left as it was, and why, one line each.
pub type Skipped = Vec<String>;

/// Makes the profile the connection the settings hold: its provider, model,
/// preset, templates and key, each where SillyTavern keeps it, so that
/// SillyTavern opens on the same connection. A setting that names a preset,
/// template or key the data folder lacks is skipped and said so, as the
/// connection manager goes on after its warning.
pub fn apply(
    profile: &Profile,
    data: &DataDir,
    settings: &mut Settings,
    secrets: &mut Secrets,
) -> Skipped {
    let mut skipped = Skipped::new();
    let api = profile
        .api
        .clone()
        .or_else(|| current_api(settings, profile.mode));
    match profile.mode {
        Mode::Cc => apply_chat(profile, api.as_deref(), data, settings, &mut skipped),
        Mode::Tc => apply_text(profile, api.as_deref(), data, settings, &mut skipped),
    }
    let mut template = |name: &Option<String>, kind, key, state: &Option<String>| {
        if let Some(name) = name {
            load(
                data,
                settings,
                kind,
                name,
                key,
                flag(state.as_deref()),
                &mut skipped,
            );
        } else if let Some(on) = flag(state.as_deref()) {
            settings.set(&[POWER_USER, key, "enabled"], Value::Bool(on));
        }
    };
    template(
        &profile.instruct,
        Kind::Instruct,
        "instruct",
        &profile.instruct_state,
    );
    template(&profile.context, Kind::Context, "context", &None);
    template(
        &profile.sysprompt,
        Kind::Sysprompt,
        "sysprompt",
        &profile.sysprompt_state,
    );
    template(
        &profile.reasoning_template,
        Kind::Reasoning,
        "reasoning",
        &None,
    );
    if let Some(text) = &profile.start_reply_with {
        settings.set(
            &[POWER_USER, "user_prompt_bias"],
            Value::from(text.as_str()),
        );
    }
    if let Some(text) = &profile.stop_strings {
        settings.set(
            &[POWER_USER, "custom_stopping_strings"],
            Value::from(text.as_str()),
        );
    }
    if let Some(id) = &profile.secret_id {
        let service = api.as_deref().and_then(Service::from_slug);
        if !service.is_some_and(|service| secrets.select(service.name(), id)) {
            skipped.push(format!("secret-id: no key {id:?} for this provider"));
        }
    }
    for (key, value) in [
        ("proxy", &profile.proxy),
        ("tokenizer", &profile.tokenizer),
        ("regex-preset", &profile.regex_preset),
    ] {
        if value.is_some() {
            skipped.push(format!("{key}: taverne does not switch it yet"));
        }
    }
    Profiles::select(settings, Some(&profile.id));
    skipped
}

fn apply_chat(
    profile: &Profile,
    api: Option<&str>,
    data: &DataDir,
    settings: &mut Settings,
    skipped: &mut Skipped,
) {
    settings.set(&MAIN_API, Value::from(CHAT_COMPLETION));
    if let Some(api) = &profile.api {
        settings.set(&SOURCE, Value::from(api.as_str()));
    }
    if let (Some(model), Some(api)) = (&profile.model, api) {
        settings.set(
            &["oai_settings", &chat_model_key(api)],
            Value::from(model.as_str()),
        );
    }
    if let Some(name) = &profile.preset {
        if exists(data, Kind::OpenAiSettings, name) {
            settings.set(&CC_PRESET, Value::from(name.as_str()));
        } else {
            skipped.push(format!("preset: no chat completion preset {name:?}"));
        }
    }
    if let Some(url) = &profile.api_url {
        settings.set(&CUSTOM_URL, Value::from(url.as_str()));
    }
    if let Some(how) = &profile.prompt_post_processing {
        settings.set(&POST_PROCESSING, Value::from(how.as_str()));
    }
}

fn apply_text(
    profile: &Profile,
    api: Option<&str>,
    data: &DataDir,
    settings: &mut Settings,
    skipped: &mut Skipped,
) {
    match api {
        Some(api) if OWN_MAIN_API.contains(&api) => settings.set(&MAIN_API, Value::from(api)),
        Some(api) => {
            settings.set(&MAIN_API, Value::from(TEXT_COMPLETION));
            settings.set(&TC_TYPE, Value::from(api));
        }
        None => settings.set(&MAIN_API, Value::from(TEXT_COMPLETION)),
    }
    if let (Some(model), Some(api)) = (&profile.model, api) {
        settings.set(
            &[TEXTGEN, &format!("{api}_model")],
            Value::from(model.as_str()),
        );
    }
    if let (Some(url), Some(api)) = (&profile.api_url, api) {
        settings.set(&[TEXTGEN, "server_urls", api], Value::from(url.as_str()));
    }
    if let Some(name) = &profile.preset {
        if exists(data, Kind::TextGenSettings, name) {
            settings.set(&TC_PRESET, Value::from(name.as_str()));
        } else {
            skipped.push(format!("preset: no text completion preset {name:?}"));
        }
    }
}

/// The connection the settings hold now, as a profile named `name`: what
/// SillyTavern's "Create" button in the connection manager saves.
pub fn capture(settings: &Settings, secrets: &Secrets, mode: Mode, name: &str) -> Profile {
    let text = |path: &[&str]| settings.at(path).and_then(Value::as_str).map(str::to_owned);
    let power = |key: &str, field: &str| text(&[POWER_USER, key, field]);
    let state = |key: &str| {
        settings
            .at(&[POWER_USER, key, "enabled"])
            .and_then(Value::as_bool)
            .map(|on| on.to_string())
    };
    let api = current_api(settings, mode);
    let (model, preset, api_url) = match (mode, api.as_deref()) {
        (Mode::Cc, api) => (
            api.and_then(|api| text(&["oai_settings", &chat_model_key(api)])),
            text(&CC_PRESET),
            (api == Some(Service::Custom.slug()))
                .then(|| text(&CUSTOM_URL))
                .flatten(),
        ),
        (Mode::Tc, Some(api)) => (
            text(&[TEXTGEN, &format!("{api}_model")]),
            text(&TC_PRESET),
            text(&[TEXTGEN, "server_urls", api]),
        ),
        (Mode::Tc, None) => (None, text(&TC_PRESET), None),
    };
    let secret_id = api
        .as_deref()
        .and_then(Service::from_slug)
        .and_then(|service| {
            secrets
                .list(service.name())
                .into_iter()
                .find(|entry| entry.active)
        })
        .map(|entry| entry.id);
    let templates = mode == Mode::Tc;
    Profile {
        name: name.to_owned(),
        mode,
        api,
        model,
        preset,
        api_url,
        secret_id,
        instruct: power("instruct", "name").filter(|_| templates),
        instruct_state: state("instruct").filter(|_| templates),
        context: power("context", "name").filter(|_| templates),
        sysprompt: power("sysprompt", "name").filter(|_| templates),
        sysprompt_state: state("sysprompt").filter(|_| templates),
        reasoning_template: power("reasoning", "name"),
        start_reply_with: text(&[POWER_USER, "user_prompt_bias"]),
        stop_strings: text(&[POWER_USER, "custom_stopping_strings"]),
        prompt_post_processing: text(&POST_PROCESSING).filter(|_| mode == Mode::Cc),
        ..Profile::default()
    }
}

/// The provider the settings use now for `mode`.
fn current_api(settings: &Settings, mode: Mode) -> Option<String> {
    let text = |path: &[&str]| settings.at(path).and_then(Value::as_str).map(str::to_owned);
    match mode {
        Mode::Cc => text(&SOURCE),
        Mode::Tc => text(&MAIN_API)
            .filter(|api| OWN_MAIN_API.contains(&api.as_str()))
            .or_else(|| text(&TC_TYPE)),
    }
}

/// The `oai_settings` key the model of chat completion source `api` sits
/// under, `{source}_model` but for Google AI Studio's.
fn chat_model_key(api: &str) -> String {
    match api {
        "makersuite" => "google_model".to_owned(),
        api => format!("{api}_model"),
    }
}

fn flag(state: Option<&str>) -> Option<bool> {
    match state? {
        "true" | "on" | "1" => Some(true),
        "false" | "off" | "0" => Some(false),
        _ => None,
    }
}

fn exists(data: &DataDir, kind: Kind, name: &str) -> bool {
    Folder::new(data, kind)
        .names()
        .is_ok_and(|names| names.iter().any(|found| found == name))
}

/// Puts the template `name` of `kind` in `power_user.{key}`, as SillyTavern's
/// template pickers load one, keeping whether it is on unless `on` says.
fn load(
    data: &DataDir,
    settings: &mut Settings,
    kind: Kind,
    name: &str,
    key: &str,
    on: Option<bool>,
    skipped: &mut Skipped,
) {
    let Ok(mut fields) = Folder::new(data, kind).read(name) else {
        skipped.push(format!("{key}: no template {name:?}"));
        return;
    };
    let enabled = on.or_else(|| {
        settings
            .at(&[POWER_USER, key, "enabled"])
            .and_then(Value::as_bool)
    });
    fields.insert("name".to_owned(), Value::from(name));
    if let Some(on) = enabled {
        fields.insert("enabled".to_owned(), Value::Bool(on));
    }
    settings.set(&[POWER_USER, key], Value::Object(Map::from_iter(fields)));
}
