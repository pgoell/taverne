use axum::extract::{Query, State};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::Error;
use crate::api::state::Shared;
use crate::prompt::regex::script::{Script, Substitute};
use crate::prompt::regex::scripts::{Character, Preset, Scripts, Sources};
use crate::store::characters::Characters;
use crate::store::data_dir::Kind as Folder;
use crate::store::presets::folder::Folder as Presets;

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

/// The display scripts a chat runs, in the order they run.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = display::Scripts)]
pub struct DisplayScripts {
    pub scripts: Vec<DisplayScript>,
}

/// Whose chat the scripts are for.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct Whose {
    /// The card's file name without `.png`. Left out, only the settings' and
    /// the preset's scripts are listed, as for a group chat.
    pub card: Option<String>,
}

/// The regex scripts that change how a chat's messages are shown: the
/// settings' own, the selected chat completion preset's and the card's, each
/// once the settings allow it, less the disabled ones.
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
    let name = settings.preset().unwrap_or_default();
    let fields = if name.is_empty() {
        serde_json::Map::new()
    } else {
        Presets::new(shared.data(), Folder::OpenAiSettings)
            .read(name)
            .unwrap_or_default()
    };
    let card = whose
        .card
        .as_deref()
        .map(|stem| {
            Characters::new(shared.data().clone())
                .read(stem)
                .map(|character| (format!("{stem}.png"), character))
        })
        .transpose()?;
    let scripts = Scripts::gather(&Sources {
        settings: &settings,
        character: card.as_ref().map(|(avatar, character)| Character {
            avatar,
            card: &character.card,
        }),
        preset: Some(Preset {
            api: "openai",
            name,
            extensions: fields.get("extensions"),
        }),
    });
    Ok(axum::Json(DisplayScripts {
        scripts: scripts
            .scripts()
            .iter()
            .filter(|script| script.markdown_only && !script.disabled)
            .map(DisplayScript::from)
            .collect(),
    }))
}

/// The route over the scripts that change how messages are shown.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new().routes(routes!(list))
}
