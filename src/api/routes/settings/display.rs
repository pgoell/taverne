use axum::extract::{Path, Query, State};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::{Code, Error, Failure, Json};
use crate::api::state::Shared;
use crate::prompt::regex::script::{Script, Substitute};
use crate::prompt::regex::scripts::{Character, Preset, Scripts, Sources};
use crate::store::characters::Characters;
use crate::store::data_dir::Kind as Folder;
use crate::store::presets::folder::Folder as Presets;
use crate::store::settings::file::Settings;
use crate::store::settings::profiles::profile::Mode;
use crate::store::settings::profiles::target::Target;
use crate::store::settings::tags;

const GLOBAL_REGEX: [&str; 2] = ["extension_settings", "regex"];
const PRESET_ALLOWED: [&str; 2] = ["extension_settings", "preset_allowed_regex"];
const CARD_ALLOWED: [&str; 2] = ["extension_settings", "character_allowed_regex"];
const REGEX_SCRIPTS: &str = "regex_scripts";

/// How a script's find pattern takes the macros in it.
#[derive(Clone, Copy, Debug, Serialize, ToSchema)]
#[schema(as = display::Substitution)]
#[serde(rename_all = "snake_case")]
pub enum Substitution {
    /// It does not.
    None,
    /// As they are.
    Raw,
    /// With each value's regex syntax escaped.
    Escaped,
}

/// A regex script that only changes how a message is shown, which the
/// frontend runs over a message before it renders it, as SillyTavern's
/// `messageFormatting` runs `getRegexedString` with `isMarkdown`.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = display::Script)]
pub struct DisplayScript {
    /// The script's identifier.
    pub id: String,
    /// The script's human-readable name.
    pub name: String,
    /// The pattern, as `/body/flags` or a bare body, in JavaScript syntax.
    pub find: String,
    /// What a match becomes: `$1`, `$<name>` and `{{match}}` stand for what
    /// was matched.
    pub replace: String,
    /// Strings taken out of each group before it goes into the replacement.
    pub trim: Vec<String>,
    /// The places it runs at: 1 for what the user writes, 2 for what the
    /// model answers, 6 for reasoning.
    pub placement: Vec<i64>,
    /// The shallowest message it runs on, counted from the newest, which is 0.
    pub min_depth: Option<f64>,
    /// The deepest message it runs on.
    pub max_depth: Option<f64>,
    pub substitute: Substitution,
}

impl From<&Script> for DisplayScript {
    fn from(script: &Script) -> Self {
        Self {
            id: script.id.clone(),
            name: script.name.clone(),
            find: script.find.clone(),
            replace: script.replace.clone(),
            trim: script.trim.clone(),
            placement: script.placement.clone(),
            min_depth: script.min_depth,
            max_depth: script.max_depth,
            substitute: match script.substitute {
                Substitute::None => Substitution::None,
                Substitute::Raw => Substitution::Raw,
                Substitute::Escaped => Substitution::Escaped,
            },
        }
    }
}

/// Where bundled display scripts live when they are not allowed yet.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, ToSchema, PartialEq, Eq)]
#[schema(as = display::SourceKind)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    Preset,
    Card,
}

/// A preset or card that carries enabled display scripts which settings do
/// not currently allow to run.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = display::Unallowed)]
pub struct Unallowed {
    pub kind: SourceKind,
    /// The preset's API key (`openai` or `textgenerationwebui`), absent for a card.
    pub api: Option<String>,
    /// The preset's name or the card's stem without `.png`.
    pub name: String,
    /// How many enabled display scripts it carries.
    pub count: usize,
}

/// The display scripts a chat runs, in the order they run, and any bundled
/// display scripts currently kept off by the allowlist.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = display::Scripts)]
pub struct DisplayScripts {
    pub scripts: Vec<DisplayScript>,
    pub unallowed: Vec<Unallowed>,
}

/// One global regex script as the Display settings tab lists it.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = display::ManagedScript)]
pub struct ManagedScript {
    pub id: String,
    pub name: String,
    pub find: String,
    pub disabled: bool,
    pub markdown_only: bool,
    pub prompt_only: bool,
}

/// A bundled regex script source (active preset or allowed card) for the
/// Display settings tab.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = display::SourceSummary)]
pub struct SourceSummary {
    pub kind: SourceKind,
    pub api: Option<String>,
    pub name: String,
    pub allowed: bool,
    pub display_count: usize,
}

/// Everything the Display settings tab shows about regex scripts.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = display::Overview)]
pub struct Overview {
    pub global: Vec<ManagedScript>,
    pub active_preset: Option<SourceSummary>,
    pub allowed_cards: Vec<String>,
}

/// Turns a global regex script on or off.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = display::ToggleScript)]
#[serde(deny_unknown_fields)]
pub struct ToggleScript {
    pub disabled: bool,
}

/// Allows or disallows a preset's or card's bundled regex scripts.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = display::AllowRequest)]
#[serde(deny_unknown_fields)]
pub struct AllowRequest {
    pub kind: SourceKind,
    /// Required for a preset (`openai` or `textgenerationwebui`).
    #[serde(default)]
    pub api: Option<String>,
    /// Preset name or card stem without `.png`.
    pub name: String,
    pub allowed: bool,
}

/// Whose chat the scripts are for.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct Whose {
    /// The card's file name without `.png`. Left out, only the settings' and
    /// the preset's scripts are listed, as for a group chat.
    pub card: Option<String>,
}

struct ActivePreset {
    api: &'static str,
    name: String,
    fields: Map<String, Value>,
}

fn active_preset(shared: &Shared, settings: &Settings) -> ActivePreset {
    let tc =
        settings.at(&["main_api"]).and_then(Value::as_str) == Some(Target::main_api_of(Mode::Tc));
    let (api, folder, name) = if tc {
        let name = settings
            .at(&["textgenerationwebui_settings", "preset"])
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        ("textgenerationwebui", Folder::TextGenSettings, name)
    } else {
        let name = settings.preset().unwrap_or_default().to_owned();
        ("openai", Folder::OpenAiSettings, name)
    };
    let fields = if name.is_empty() {
        Map::new()
    } else {
        Presets::new(shared.data(), folder)
            .read(&name)
            .unwrap_or_default()
    };
    ActivePreset { api, name, fields }
}

fn listed(list: Option<&Value>, name: &str) -> bool {
    list.and_then(Value::as_array)
        .is_some_and(|items| items.iter().any(|item| item.as_str() == Some(name)))
}

fn preset_allowed(settings: &Settings, api: &str, name: &str) -> bool {
    listed(
        settings
            .at(&PRESET_ALLOWED)
            .and_then(|by_api| by_api.get(api)),
        name,
    )
}

fn card_allowed(settings: &Settings, avatar: &str) -> bool {
    listed(settings.at(&CARD_ALLOWED), avatar)
}

fn count_display_scripts(raw: Option<&Value>) -> usize {
    Script::list(raw)
        .iter()
        .filter(|script| script.markdown_only && !script.disabled)
        .count()
}

/// The regex scripts that change how a chat's messages are shown: the
/// settings' own, the selected preset's and the card's, each once the settings
/// allow it, less the disabled ones, plus any bundled display scripts waiting
/// to be allowed.
#[utoipa::path(
    get,
    path = "/regex/display",
    operation_id = "listDisplayScripts",
    tag = "regex",
    params(Whose),
    responses((status = OK, description = "The display scripts, in the order they run.", body = DisplayScripts)),
)]
async fn list(
    State(shared): State<Shared>,
    Query(whose): Query<Whose>,
) -> Result<axum::Json<DisplayScripts>, Error> {
    let settings = shared.settings()?;
    let active = active_preset(&shared, &settings);
    let card = whose
        .card
        .as_deref()
        .map(|stem| {
            Characters::new(shared.data().clone())
                .read(stem)
                .map(|character| (stem.to_owned(), format!("{stem}.png"), character))
        })
        .transpose()?;
    let scripts = Scripts::gather(&Sources {
        settings: &settings,
        character: card.as_ref().map(|(_, avatar, character)| Character {
            avatar,
            card: &character.card,
        }),
        preset: Some(Preset {
            api: active.api,
            name: &active.name,
            extensions: active.fields.get("extensions"),
        }),
    });
    let mut unallowed = Vec::new();
    let preset_count = count_display_scripts(
        active
            .fields
            .get("extensions")
            .and_then(|found| found.get(REGEX_SCRIPTS)),
    );
    if !active.name.is_empty()
        && preset_count > 0
        && !preset_allowed(&settings, active.api, &active.name)
    {
        unallowed.push(Unallowed {
            kind: SourceKind::Preset,
            api: Some(active.api.to_owned()),
            name: active.name,
            count: preset_count,
        });
    }
    if let Some((stem, avatar, character)) = &card {
        let card_count =
            count_display_scripts(character.card.extensions.unknown.get(REGEX_SCRIPTS));
        if card_count > 0 && !card_allowed(&settings, avatar) {
            unallowed.push(Unallowed {
                kind: SourceKind::Card,
                api: None,
                name: stem.clone(),
                count: card_count,
            });
        }
    }
    Ok(axum::Json(DisplayScripts {
        scripts: scripts
            .scripts()
            .iter()
            .filter(|script| script.markdown_only && !script.disabled)
            .map(DisplayScript::from)
            .collect(),
        unallowed,
    }))
}

fn build_overview(shared: &Shared, settings: &Settings) -> Overview {
    let global = Script::list(settings.at(&GLOBAL_REGEX))
        .into_iter()
        .map(|script| ManagedScript {
            id: script.id,
            name: script.name,
            find: script.find,
            disabled: script.disabled,
            markdown_only: script.markdown_only,
            prompt_only: script.prompt_only,
        })
        .collect();
    let active = active_preset(shared, settings);
    let active_preset = (!active.name.is_empty()).then(|| {
        let display_count = count_display_scripts(
            active
                .fields
                .get("extensions")
                .and_then(|found| found.get(REGEX_SCRIPTS)),
        );
        SourceSummary {
            kind: SourceKind::Preset,
            api: Some(active.api.to_owned()),
            allowed: preset_allowed(settings, active.api, &active.name),
            name: active.name,
            display_count,
        }
    });
    let allowed_cards = settings
        .at(&CARD_ALLOWED)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(|avatar| avatar.strip_suffix(".png").unwrap_or(avatar).to_owned())
                .collect()
        })
        .unwrap_or_default();
    Overview {
        global,
        active_preset,
        allowed_cards,
    }
}

/// Lists global regex scripts and bundled-script permissions for Settings.
#[utoipa::path(
    get,
    path = "/regex/overview",
    operation_id = "readRegexOverview",
    tag = "regex",
    responses((status = OK, description = "Global regex scripts and bundled-script allowlists.", body = Overview)),
)]
async fn overview(State(shared): State<Shared>) -> Result<axum::Json<Overview>, Error> {
    let settings = shared.settings()?;
    Ok(axum::Json(build_overview(&shared, &settings)))
}

/// Enables or disables one global regex script in `extension_settings.regex`.
#[utoipa::path(
    put,
    path = "/regex/scripts/{id}",
    operation_id = "toggleRegexScript",
    tag = "regex",
    params(("id" = String, Path, description = "The script's identifier.")),
    request_body = ToggleScript,
    responses(
        (status = OK, description = "The updated overview.", body = Overview),
        (status = NOT_FOUND, description = "No global script with that id.", body = Failure),
    ),
)]
async fn toggle_script(
    State(shared): State<Shared>,
    Path(id): Path<String>,
    Json(body): Json<ToggleScript>,
) -> Result<axum::Json<Overview>, Error> {
    let kept = Settings::change::<_, Error>(shared.data(), |settings| {
        let mut all = settings
            .at(&GLOBAL_REGEX)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let target = all
            .iter_mut()
            .find(|item| item.get("id").and_then(Value::as_str) == Some(id.as_str()))
            .and_then(Value::as_object_mut)
            .ok_or_else(|| Error::new(Code::NotFound, format!("no regex script {id:?}")))?;
        target.insert("disabled".to_owned(), Value::Bool(body.disabled));
        settings.set(&GLOBAL_REGEX, Value::Array(all));
        Ok(build_overview(&shared, settings))
    })?;
    Ok(axum::Json(kept))
}

fn update_string_list(list: Option<&Value>, entry: &str, allowed: bool) -> Value {
    let mut kept: Vec<String> = list
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    kept.retain(|item| item != entry);
    if allowed {
        kept.push(entry.to_owned());
    }
    Value::from(kept)
}

/// Allows or disallows bundled regex scripts for a preset or character card.
#[utoipa::path(
    put,
    path = "/regex/allow",
    operation_id = "setRegexAllowed",
    tag = "regex",
    request_body = AllowRequest,
    responses(
        (status = OK, description = "The updated overview.", body = Overview),
        (status = BAD_REQUEST, description = "Missing preset api or empty name.", body = Failure),
    ),
)]
async fn set_allowed(
    State(shared): State<Shared>,
    Json(body): Json<AllowRequest>,
) -> Result<axum::Json<Overview>, Error> {
    if body.name.trim().is_empty() {
        return Err(Error::new(
            Code::BadRequest,
            "a preset or card name is required",
        ));
    }
    let kept = Settings::change::<_, Error>(shared.data(), |settings| {
        match body.kind {
            SourceKind::Preset => {
                let api = body
                    .api
                    .as_deref()
                    .filter(|api| matches!(*api, "openai" | "textgenerationwebui"))
                    .ok_or_else(|| {
                        Error::new(
                            Code::BadRequest,
                            "api must be openai or textgenerationwebui",
                        )
                    })?;
                let mut by_api = settings
                    .at(&PRESET_ALLOWED)
                    .and_then(Value::as_object)
                    .cloned()
                    .unwrap_or_default();
                let updated = update_string_list(by_api.get(api), &body.name, body.allowed);
                by_api.insert(api.to_owned(), updated);
                settings.set(&PRESET_ALLOWED, Value::Object(by_api));
            }
            SourceKind::Card => {
                let avatar = tags::character_key(&body.name);
                let updated = update_string_list(settings.at(&CARD_ALLOWED), &avatar, body.allowed);
                settings.set(&CARD_ALLOWED, updated);
            }
        }
        Ok(build_overview(&shared, settings))
    })?;
    Ok(axum::Json(kept))
}

/// The routes over the scripts that change how messages are shown.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(list))
        .routes(routes!(overview))
        .routes(routes!(toggle_script))
        .routes(routes!(set_allowed))
}
