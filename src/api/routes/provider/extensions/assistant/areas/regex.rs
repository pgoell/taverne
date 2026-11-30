//! The global regex scripts, `extension_settings.regex`, read and proposed.

use serde_json::{Map, Value, json};

use super::super::change::{Applied, Field, Target};
use super::super::fields::{self, Kind, Spec, fresh_id};
use super::super::tools::{Ran, Refusal, tool};
use crate::api::error::{Code, Error};
use crate::api::state::Shared;
use crate::provider::backend::Tool;
use crate::store::settings::file::Settings;

const AT: [&str; 2] = ["extension_settings", "regex"];

/// The fields of a script, by the names SillyTavern's regex extension gives
/// them.
const SPEC: Spec = &[
    ("scriptName", Kind::Text),
    ("findRegex", Kind::Text),
    ("replaceString", Kind::Text),
    ("trimStrings", Kind::Texts),
    ("placement", Kind::Wholes),
    ("disabled", Kind::Flag),
    ("markdownOnly", Kind::Flag),
    ("promptOnly", Kind::Flag),
    ("runOnEdit", Kind::Flag),
    ("substituteRegex", Kind::Whole),
];

pub(in super::super) fn tools() -> Vec<Tool> {
    vec![
        tool(
            "list_regex_scripts",
            "Lists the global regex scripts with every field the assistant can change. findRegex is written /pattern/flags. placement: 1 user input, 2 AI output, 3 slash commands, 5 world info, 6 reasoning. markdownOnly changes only what is shown, promptOnly only what the model is sent. substituteRegex: 0 no macros in the pattern, 1 raw, 2 escaped.",
            json!({"type": "object", "properties": {}}),
        ),
        tool(
            "propose_regex_script",
            "Proposes a new global regex script, or changes to one. Nothing is saved until the user applies it.",
            json!({
                "type": "object",
                "properties": {
                    "id": {"type": "string", "description": "The script to change. Leave it out for a new script."},
                    "summary": {"type": "string", "description": "One sentence on what the proposal does."},
                    "fields": fields::properties(SPEC),
                },
                "required": ["summary", "fields"],
            }),
        ),
    ]
}

pub(in super::super) fn run(
    shared: &Shared,
    name: &str,
    arguments: &Value,
) -> Option<Result<Ran, Refusal>> {
    let ran = match name {
        "list_regex_scripts" => list(shared),
        "propose_regex_script" => propose(shared, arguments),
        _ => return None,
    };
    Some(ran)
}

fn scripts(settings: &Settings) -> Vec<Map<String, Value>> {
    settings
        .at(&AT)
        .and_then(Value::as_array)
        .map(|scripts| {
            scripts
                .iter()
                .filter_map(Value::as_object)
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

fn id_of(script: &Map<String, Value>) -> &str {
    script.get("id").and_then(Value::as_str).unwrap_or_default()
}

fn list(shared: &Shared) -> Result<Ran, Refusal> {
    let found: Vec<Value> = scripts(&shared.settings()?)
        .iter()
        .map(|script| {
            let mut shown = fields::view(SPEC, script);
            shown.insert("id".to_owned(), json!(id_of(script)));
            Value::Object(shown)
        })
        .collect();
    let shown = format!("Listed {} regex scripts", found.len());
    Ok(Ran::read(json!(found), shown))
}

fn propose(shared: &Shared, arguments: &Value) -> Result<Ran, Refusal> {
    let (summary, given) = super::proposal_of(arguments)?;
    let id = arguments
        .get("id")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let held = match &id {
        Some(id) => Some(
            scripts(&shared.settings()?)
                .into_iter()
                .find(|script| id_of(script) == id)
                .ok_or_else(|| Refusal(format!("there is no regex script {id:?}")))?,
        ),
        None => None,
    };
    if let Some(find) = given.get("findRegex").and_then(Value::as_str)
        && !(find.starts_with('/') && find[1..].contains('/'))
    {
        return Err(Refusal(format!(
            "write findRegex as /pattern/flags, such as /{find}/g"
        )));
    }
    let fields = fields::proposed(SPEC, held.as_ref(), given)?;
    let title = held
        .as_ref()
        .or(Some(given))
        .and_then(|script| script.get("scriptName"))
        .and_then(Value::as_str)
        .unwrap_or("a regex script")
        .to_owned();
    Ok(Ran::proposed(Target::Regex { id }, title, summary, fields))
}

pub(in super::super) fn apply(
    shared: &Shared,
    id: Option<&str>,
    fields: &[Field],
) -> Result<Applied, Error> {
    Settings::change::<_, Error>(shared.data(), |settings| {
        let mut all = scripts(settings);
        let at = match id {
            Some(id) => Some(
                all.iter()
                    .position(|script| id_of(script) == id)
                    .ok_or_else(|| Error::new(Code::NotFound, "the regex script is gone"))?,
            ),
            None => None,
        };
        let afters = fields::chosen(SPEC, at.map(|at| &all[at]), fields)?;
        let written = match at {
            Some(at) => {
                all[at].extend(afters);
                id_of(&all[at]).to_owned()
            }
            None => {
                let id = fresh_id();
                let mut script = json!({
                    "id": id, "scriptName": "", "findRegex": "", "replaceString": "",
                    "trimStrings": [], "placement": [2], "disabled": false,
                    "markdownOnly": false, "promptOnly": false, "runOnEdit": true,
                    "substituteRegex": 0, "minDepth": null, "maxDepth": null,
                })
                .as_object()
                .cloned()
                .unwrap_or_default();
                script.extend(afters);
                all.push(script);
                id
            }
        };
        settings.set(
            &AT,
            Value::Array(all.into_iter().map(Value::Object).collect()),
        );
        Ok(Applied { target: written })
    })
}
