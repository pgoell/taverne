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
use crate::api::error::{Code, Error};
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
    opt_text(arguments, key).ok_or_else(|| Refusal(format!("give {key}")))
}

/// Optional text argument `key`, treating null and blank strings as omitted.
fn opt_text(arguments: &Value, key: &str) -> Option<String> {
    arguments
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|given| !given.is_empty())
        .map(str::to_owned)
}

/// Ensures `key` is present and non-blank in `afters` when creating a new item,
/// or non-blank whenever present on an update.
fn require_text(
    afters: &Map<String, Value>,
    key: &str,
    creating: bool,
    message: &str,
) -> Result<(), Error> {
    match afters.get(key).and_then(Value::as_str) {
        Some(value) if value.trim().is_empty() => Err(Error::new(Code::BadRequest, message)),
        None if creating => Err(Error::new(Code::BadRequest, message)),
        _ => Ok(()),
    }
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
