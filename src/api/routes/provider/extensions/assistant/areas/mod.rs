//! The areas of the app the assistant reads and proposes changes to, one
//! module each, and the arguments every proposal shares.

pub(super) mod characters;
pub(super) mod personas;
pub(super) mod prompts;
pub(super) mod quick_replies;
pub(super) mod regex;
pub(super) mod worlds;

use serde_json::{Map, Value};

use super::tools::{Ran, Refusal};
use crate::api::state::Shared;
use crate::provider::backend::Tool;

/// One area of the app: the tools it offers, and running one of them, which
/// answers `None` for a tool that is not the area's own.
pub(super) struct Area {
    pub tools: fn() -> Vec<Tool>,
    pub run: fn(&Shared, &str, &Value) -> Option<Result<Ran, Refusal>>,
}

pub(super) const AREAS: [Area; 6] = [
    Area {
        tools: characters::tools,
        run: characters::run,
    },
    Area {
        tools: worlds::tools,
        run: worlds::run,
    },
    Area {
        tools: prompts::tools,
        run: prompts::run,
    },
    Area {
        tools: regex::tools,
        run: regex::run,
    },
    Area {
        tools: quick_replies::tools,
        run: quick_replies::run,
    },
    Area {
        tools: personas::tools,
        run: personas::run,
    },
];

/// The text argument `key`, which the call must give.
fn text(arguments: &Value, key: &str) -> Result<String, Refusal> {
    arguments
        .get(key)
        .and_then(Value::as_str)
        .filter(|given| !given.trim().is_empty())
        .map(str::to_owned)
        .ok_or_else(|| Refusal(format!("give {key}")))
}

/// The `summary` and the `fields` of a proposal.
fn proposal_of(arguments: &Value) -> Result<(String, &Map<String, Value>), Refusal> {
    let summary = arguments
        .get("summary")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let fields = arguments
        .get("fields")
        .and_then(Value::as_object)
        .ok_or_else(|| Refusal::from("give fields, an object of the fields that change"))?;
    Ok((summary, fields))
}
