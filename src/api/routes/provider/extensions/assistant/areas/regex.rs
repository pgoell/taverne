//! The global regex scripts, `extension_settings.regex`, read, tested and
//! proposed.

use serde_json::{Map, Value, json};

use super::super::change::{Applied, Field, Target};
use super::super::fields::{self, Spec, flag, fresh_id, text, texts, whole, wholes};
use super::super::tools::{Ran, Refusal, tool};
use crate::api::error::{Code, Error};
use crate::api::state::Shared;
use crate::prompt::regex::pattern::Pattern;
use crate::provider::backend::Tool;
use crate::store::settings::file::Settings;

const AT: [&str; 2] = ["extension_settings", "regex"];
const PLACEMENTS: &[i64] = &[1, 2, 3, 5, 6];
const DEFAULT_PLACEMENT: &[i64] = &[2];
const SUBSTITUTE_MODES: &[i64] = &[0, 1, 2];

/// The fields of a script, by the names and defaults SillyTavern's regex
/// extension gives them.
const SPEC: Spec = &[
    text("scriptName").description("Name of the regex script."),
    text("findRegex").description("JavaScript regex written /pattern/flags."),
    text("replaceString").description("Replacement text ($1, $&, {{match}} supported)."),
    texts("trimStrings").description("Full list of strings trimmed from matched text."),
    wholes("placement")
        .default_wholes(DEFAULT_PLACEMENT)
        .allowed(PLACEMENTS)
        .description("1 user input, 2 AI output, 3 slash commands, 5 world info, 6 reasoning."),
    flag("disabled").description("When true, the script does not run."),
    flag("markdownOnly").description("Apply only to rendered display text."),
    flag("promptOnly").description("Apply only to text sent to the model."),
    flag("runOnEdit")
        .default_flag(true)
        .description("Run when a message is edited."),
    whole("substituteRegex")
        .default_whole(0)
        .allowed(SUBSTITUTE_MODES)
        .description("Macro substitution in pattern: 0 none, 1 raw, 2 escaped."),
];

pub(in super::super) fn tools() -> Vec<Tool> {
    vec![
        tool(
            "list_regex_scripts",
            "Lists the global regex scripts with every field the assistant can change. findRegex is written /pattern/flags. placement: 1 user input, 2 AI output, 3 slash commands, 5 world info, 6 reasoning. markdownOnly changes only what is shown, promptOnly only what the model is sent. substituteRegex: 0 no macros in the pattern, 1 raw, 2 escaped.",
            json!({"type": "object", "properties": {}}),
        ),
        tool(
            "test_regex",
            "Tests a /pattern/flags regex and replacement string against sample inputs using Taverne's actual regex engine before proposing a script.",
            json!({
                "type": "object",
                "properties": {
                    "findRegex": {"type": "string", "description": "JavaScript regex written /pattern/flags."},
                    "replaceString": {"type": "string", "description": "Replacement text (defaults to empty string)."},
                    "samples": {"type": "array", "items": {"type": "string"}, "description": "Sample inputs to test against."}
                },
                "required": ["findRegex", "samples"],
            }),
        ),
        tool(
            "propose_regex_script",
            "Proposes a new global regex script, or changes to one. A new script needs `scriptName` and a valid `/pattern/flags` `findRegex`. Nothing is saved until the user applies it.",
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
        "test_regex" => test_regex(arguments),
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

fn validate_find_regex(find: &str) -> Result<Pattern, String> {
    let Some(rest) = find.strip_prefix('/') else {
        return Err(format!(
            "write findRegex as /pattern/flags, such as /{find}/g"
        ));
    };
    let Some(closing) = rest.rfind('/') else {
        return Err(format!(
            "write findRegex as /pattern/flags, such as /{find}/g"
        ));
    };
    if rest[..closing].is_empty() {
        return Err("findRegex cannot have an empty pattern".to_owned());
    }
    Pattern::parse(find).ok_or_else(|| format!("findRegex {find:?} is not a valid regex"))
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

fn test_regex(arguments: &Value) -> Result<Ran, Refusal> {
    let find = super::text(arguments, "findRegex")?;
    let pattern = validate_find_regex(&find).map_err(Refusal)?;
    let replace = arguments
        .get("replaceString")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let samples: Vec<&str> = arguments
        .get("samples")
        .and_then(Value::as_array)
        .ok_or_else(|| Refusal::from("give samples, a list of strings to test"))?
        .iter()
        .filter_map(Value::as_str)
        .take(20)
        .collect();
    let results: Vec<Value> = samples
        .iter()
        .map(|sample| {
            let matched = pattern.test(sample);
            let output = pattern
                .replace_in(sample, replace)
                .unwrap_or_else(|| (*sample).to_owned());
            json!({"input": sample, "matched": matched, "output": output})
        })
        .collect();
    let shown = format!("Tested regex on {} samples", results.len());
    Ok(Ran::read(
        json!({"findRegex": find, "results": results}),
        shown,
    ))
}

fn propose(shared: &Shared, arguments: &Value) -> Result<Ran, Refusal> {
    let (summary, given) = super::proposal_of(arguments)?;
    let id = super::opt_text(arguments, "id");
    let held = match &id {
        Some(id) => Some(
            scripts(&shared.settings()?)
                .into_iter()
                .find(|script| id_of(script) == id)
                .ok_or_else(|| Refusal(format!("there is no regex script {id:?}")))?,
        ),
        None => None,
    };
    if let Some(find) = given.get("findRegex").and_then(Value::as_str) {
        validate_find_regex(find).map_err(Refusal)?;
    }
    if held.is_none() {
        let has_name = given
            .get("scriptName")
            .and_then(Value::as_str)
            .is_some_and(|name| !name.trim().is_empty());
        let has_find = given
            .get("findRegex")
            .and_then(Value::as_str)
            .is_some_and(|find| !find.trim().is_empty());
        if !has_name || !has_find {
            return Err(Refusal::from(
                "a new regex script needs `scriptName` and `findRegex`",
            ));
        }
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
        super::require_text(
            &afters,
            "scriptName",
            at.is_none(),
            "a regex script needs a `scriptName`",
        )?;
        super::require_text(
            &afters,
            "findRegex",
            at.is_none(),
            "a regex script needs a `findRegex`",
        )?;
        if let Some(find) = afters.get("findRegex").and_then(Value::as_str) {
            validate_find_regex(find).map_err(|reason| Error::new(Code::BadRequest, reason))?;
        }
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
