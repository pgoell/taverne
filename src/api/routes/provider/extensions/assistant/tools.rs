//! The tools the assistant may call: every area of the app it reads or
//! proposes changes to, each a row of `AREAS`.

use serde_json::{Value, json};

use super::areas::AREAS;
use super::change::{Field, Proposal, Target};
use super::fields;
use crate::api::error::Error;
use crate::api::state::Shared;
use crate::provider::backend::Tool;
use crate::store::characters::CharacterError;
use crate::store::index::IndexError;

/// Every tool the assistant is offered.
pub(super) fn offered() -> Vec<Tool> {
    AREAS.iter().flat_map(|area| (area.tools)()).collect()
}

/// What one call did.
pub(super) struct Ran {
    /// What the model is sent as the call's result.
    pub result: Value,
    /// What the user is shown of it, such as "Read Bea".
    pub shown: String,
    /// The change it proposes, whose `id` the caller fills in.
    pub proposal: Option<Proposal>,
}

impl Ran {
    pub(super) fn read(result: Value, shown: String) -> Self {
        Self {
            result,
            shown,
            proposal: None,
        }
    }

    pub(super) fn proposed(
        target: Target,
        title: String,
        summary: String,
        fields: Vec<Field>,
    ) -> Self {
        Self::proposed_with_note(target, title, summary, fields, None)
    }

    pub(super) fn proposed_with_note(
        target: Target,
        title: String,
        summary: String,
        fields: Vec<Field>,
        extra_note: Option<String>,
    ) -> Self {
        let keys: Vec<&str> = fields.iter().map(|field| field.key.as_str()).collect();
        let removed = fields::removed_list_items(&fields);
        let mut result = json!({
            "proposed": keys,
            "note": "The user now sees this proposal and decides. Nothing is saved yet.",
        });
        if !removed.is_empty() {
            let parts: Vec<String> = removed
                .iter()
                .map(|(key, count)| format!("{key} drops {count} existing item(s)"))
                .collect();
            result["warning"] = json!(format!(
                "List replacement removes existing items ({}). Double-check this was intended.",
                parts.join(", ")
            ));
        }
        if let Some(note) = extra_note {
            result["hint"] = json!(note);
        }
        Self {
            result,
            shown: format!("Proposed changes to {title}"),
            proposal: Some(Proposal {
                id: String::new(),
                target,
                title,
                summary,
                fields,
            }),
        }
    }
}

/// Why a call failed, which the model is sent as its result so that it can
/// try again.
#[derive(Debug)]
pub(super) struct Refusal(pub String);

impl From<&str> for Refusal {
    fn from(reason: &str) -> Self {
        Self(reason.to_owned())
    }
}

impl From<Error> for Refusal {
    fn from(error: Error) -> Self {
        Self(error.to_string())
    }
}

impl From<CharacterError> for Refusal {
    fn from(error: CharacterError) -> Self {
        Self(error.to_string())
    }
}

impl From<IndexError> for Refusal {
    fn from(error: IndexError) -> Self {
        Self(error.to_string())
    }
}

/// Runs the tool `name` with the `arguments` the model wrote.
pub(super) fn run(shared: &Shared, name: &str, arguments: &str) -> Result<Ran, Refusal> {
    let arguments: Value = if arguments.trim().is_empty() {
        json!({})
    } else {
        serde_json::from_str(arguments)
            .map_err(|refused| Refusal(format!("the arguments are no JSON: {refused}")))?
    };
    AREAS
        .iter()
        .find_map(|area| (area.run)(shared, name, &arguments))
        .unwrap_or_else(|| Err(Refusal(format!("there is no tool called {name:?}"))))
}

/// A tool of `name`, told to the model with `description`, taking arguments
/// of the JSON Schema `parameters`.
pub(super) fn tool(name: &str, description: &str, parameters: Value) -> Tool {
    Tool {
        name: name.to_owned(),
        description: description.to_owned(),
        parameters,
    }
}
