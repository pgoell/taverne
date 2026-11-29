use serde_json::{Map, Value};

use crate::store::data_dir::{DataDir, Kind};
use crate::store::presets::folder::Folder;
use crate::store::settings::file::Settings;
use crate::store::settings::profiles::profile::{Mode, Profile, Profiles};
use crate::store::settings::profiles::target::Target;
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

/// The preset of KoboldAI and the Horde, and that of NovelAI.
const KOBOLD_PRESET: [&str; 1] = ["preset_settings"];
const NOVEL_PRESET: [&str; 2] = ["nai_settings", "preset_settings_novel"];

/// What applying a profile left as it was, and why, one line each.
pub type Skipped = Vec<String>;

/// Makes the profile the connection the settings hold: its provider, model,
/// preset, templates and key, each where SillyTavern keeps it, so that
/// SillyTavern opens on the same connection. A setting that names a preset,
/// template or key the data folder lacks is skipped and said so, as the
/// connection manager goes on after its warning. A setting the profile's
/// `exclude` names is not applied.
pub fn apply(
    profile: &Profile,
    data: &DataDir,
    settings: &mut Settings,
    secrets: &mut Secrets,
) -> Skipped {
    let selected = &profile.id;
    let profile = &profile.included();
    let mut skipped = Skipped::new();
    let target = profile
        .api
        .as_deref()
        .map(|api| Target::of(api, profile.mode))
        .or_else(|| Target::current(settings, profile.mode));
    let main_api = target
        .as_ref()
        .map_or_else(|| Target::main_api_of(profile.mode), Target::main_api);
    settings.set(&MAIN_API, Value::from(main_api));
    match &target {
        Some(Target::Chat(source)) => apply_chat(profile, source, data, settings, &mut skipped),
        Some(Target::Text(kind)) => apply_text(profile, kind, data, settings, &mut skipped),
        Some(Target::Own(main)) => apply_own(profile, main, data, settings, &mut skipped),
        None => apply_unplaced(profile, data, settings, &mut skipped),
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
        let service = target.as_ref().and_then(Target::service);
        if !service.is_some_and(|service| secrets.select(&service.name(), id)) {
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
    Profiles::select(settings, Some(selected));
    skipped
}

fn apply_chat(
    profile: &Profile,
    source: &str,
    data: &DataDir,
    settings: &mut Settings,
    skipped: &mut Skipped,
) {
    settings.set(&SOURCE, Value::from(source));
    if let Some(model) = &profile.model {
        settings.set(
            &["oai_settings", &chat_model_key(source)],
            Value::from(model.as_str()),
        );
    }
    preset(
        profile,
        data,
        settings,
        skipped,
        Kind::OpenAiSettings,
        &CC_PRESET,
    );
    if let Some(url) = &profile.api_url {
        settings.set(&CUSTOM_URL, Value::from(url.as_str()));
    }
    if let Some(how) = &profile.prompt_post_processing {
        settings.set(&POST_PROCESSING, Value::from(how.as_str()));
    }
}

fn apply_text(
    profile: &Profile,
    kind: &str,
    data: &DataDir,
    settings: &mut Settings,
    skipped: &mut Skipped,
) {
    settings.set(&TC_TYPE, Value::from(kind));
    if let Some(model) = &profile.model {
        settings.set(
            &[TEXTGEN, &format!("{kind}_model")],
            Value::from(model.as_str()),
        );
    }
    if let Some(url) = &profile.api_url {
        settings.set(&[TEXTGEN, "server_urls", kind], Value::from(url.as_str()));
    }
    preset(
        profile,
        data,
        settings,
        skipped,
        Kind::TextGenSettings,
        &TC_PRESET,
    );
}

/// A profile that names no provider while the settings name none either: the
/// mode's preset still applies, and a model or address has nowhere to go.
fn apply_unplaced(
    profile: &Profile,
    data: &DataDir,
    settings: &mut Settings,
    skipped: &mut Skipped,
) {
    match profile.mode {
        Mode::Cc => preset(
            profile,
            data,
            settings,
            skipped,
            Kind::OpenAiSettings,
            &CC_PRESET,
        ),
        Mode::Tc => preset(
            profile,
            data,
            settings,
            skipped,
            Kind::TextGenSettings,
            &TC_PRESET,
        ),
    }
    for (key, value) in [("model", &profile.model), ("api-url", &profile.api_url)] {
        if value.is_some() {
            skipped.push(format!("{key}: no provider is named to set it for"));
        }
    }
}

/// KoboldAI, the Horde and NovelAI, which keep presets of their own and no
/// model or address a profile sets.
fn apply_own(
    profile: &Profile,
    main: &str,
    data: &DataDir,
    settings: &mut Settings,
    skipped: &mut Skipped,
) {
    if main == "novel" {
        preset(
            profile,
            data,
            settings,
            skipped,
            Kind::NovelAiSettings,
            &NOVEL_PRESET,
        );
    } else {
        preset(
            profile,
            data,
            settings,
            skipped,
            Kind::KoboldAiSettings,
            &KOBOLD_PRESET,
        );
    }
}

/// Selects the profile's preset at `path` when the folder of `kind` holds it.
fn preset(
    profile: &Profile,
    data: &DataDir,
    settings: &mut Settings,
    skipped: &mut Skipped,
    kind: Kind,
    path: &[&str],
) {
    let Some(name) = &profile.preset else {
        return;
    };
    if exists(data, kind, name) {
        settings.set(path, Value::from(name.as_str()));
    } else {
        skipped.push(format!("preset: no preset {name:?} in {}", kind.folder()));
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
    let target = Target::current(settings, mode);
    let (model, preset, api_url) = match &target {
        Some(Target::Chat(source)) => (
            text(&["oai_settings", &chat_model_key(source)]),
            text(&CC_PRESET),
            (source == Service::Custom.slug())
                .then(|| text(&CUSTOM_URL))
                .flatten(),
        ),
        Some(Target::Text(kind)) => (
            text(&[TEXTGEN, &format!("{kind}_model")]),
            text(&TC_PRESET),
            text(&[TEXTGEN, "server_urls", kind]),
        ),
        Some(Target::Own("novel")) => (None, text(&NOVEL_PRESET), None),
        Some(Target::Own(_)) => (None, text(&KOBOLD_PRESET), None),
        None if mode == Mode::Cc => (None, text(&CC_PRESET), None),
        None => (None, text(&TC_PRESET), None),
    };
    let secret_id = target
        .as_ref()
        .and_then(Target::service)
        .and_then(|service| {
            secrets
                .list(&service.name())
                .into_iter()
                .find(|entry| entry.active)
        })
        .map(|entry| entry.id);
    let templates = mode == Mode::Tc;
    Profile {
        name: name.to_owned(),
        mode,
        api: target.as_ref().map(Target::api),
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
