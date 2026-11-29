//! The tools a script registered with `/tools-register`, and running one when
//! the model calls it.
//!
//! SillyTavern keeps these in the browser's memory for as long as the page is
//! open, so taverne keeps them for as long as the server runs: nothing writes
//! them into the data folder, and a restart leaves none.

use std::sync::{Arc, Mutex, PoisonError};

use serde_json::Value as Json;
use tokio::sync::mpsc;

use super::parse::Closure;
use super::run::effect::{Abort, Sink};
use super::run::value::{Value, from_json};
use super::session::Session;
use crate::api::state::Shared;
use crate::prompt::build::tools::set::{Action, Answer, Offered};
use crate::provider::backend::Tool;

/// The prefix a tool's arguments are bound under, so that a closure reads one
/// as `{{var::arg.message}}`, which is SillyTavern's `assignNestedVariables`.
const ARG: &str = "arg";

/// A tool a script registered: what the model is told of it, and the closure
/// a call runs.
#[derive(Clone, Debug)]
pub struct Scripted {
    pub tool: Tool,
    pub display_name: String,
    pub action: Arc<Closure>,
}

/// The tools registered now, one list for the whole server.
#[derive(Debug, Default)]
pub struct Registered {
    held: Mutex<Vec<Scripted>>,
}

impl Registered {
    /// Registers `tool`, over one of the same name, as SillyTavern's
    /// `registerFunctionTool` overwrites its map entry.
    pub fn add(&self, tool: Scripted) {
        let mut held = self.held();
        held.retain(|found| found.tool.name != tool.tool.name);
        held.push(tool);
    }

    /// Unregisters the tool of that name, and answers whether there was one.
    pub fn remove(&self, name: &str) -> bool {
        let mut held = self.held();
        let before = held.len();
        held.retain(|found| found.tool.name != name);
        held.len() != before
    }

    /// The closure the tool of that name runs.
    pub fn action(&self, name: &str) -> Option<Arc<Closure>> {
        self.held()
            .iter()
            .find(|found| found.tool.name == name)
            .map(|found| Arc::clone(&found.action))
    }

    fn held(&self) -> std::sync::MutexGuard<'_, Vec<Scripted>> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What runs a registered tool when the model calls it, in the chat the reply
/// is being written for.
#[derive(Clone, Debug)]
pub struct Actions {
    state: Shared,
    /// The character whose chat the reply belongs to. A group chat has none,
    /// and a script runs in a character's chat alone.
    card: Option<String>,
    chat: String,
}

impl Actions {
    #[must_use]
    pub fn new(state: &Shared, card: Option<String>, chat: &str) -> Self {
        Self {
            state: state.clone(),
            card,
            chat: chat.to_owned(),
        }
    }
}

impl Action for Actions {
    fn offered(&self) -> Vec<Offered> {
        self.state
            .tools()
            .held()
            .iter()
            .map(|found| Offered {
                tool: found.tool.clone(),
                display_name: if found.display_name.is_empty() {
                    found.tool.name.clone()
                } else {
                    found.display_name.clone()
                },
            })
            .collect()
    }

    fn run<'a>(&'a self, name: &'a str, arguments: &'a Json) -> Answer<'a> {
        Box::pin(async move {
            let Some(action) = self.state.tools().action(name) else {
                return Err(format!("no tool is named {name}"));
            };
            let Some(card) = self.card.clone() else {
                return Err(
                    "a tool a script registered runs in a character's chat alone".to_owned(),
                );
            };
            let mut session =
                Session::open(&self.state, &card, &self.chat).map_err(|error| error.to_string())?;
            let (out, mut events) = mpsc::channel(256);
            let draining = tokio::spawn(async move { while events.recv().await.is_some() {} });
            let ran = {
                let sink = Sink::new(out);
                session
                    .closure(action, bound(arguments), &sink, Abort::default())
                    .await
            };
            draining.await.ok();
            session.keep().map_err(|error| error.to_string())?;
            ran.map(|pipe| pipe.text())
                .map_err(|error| error.to_string())
        })
    }
}

/// The call's arguments as the variables a closure reads: every field under
/// `arg.`, a nested object's fields under their own path as well, and an
/// array as the JSON it was written as, which is SillyTavern's
/// `assignNestedVariables`.
pub fn bound(arguments: &Json) -> Vec<(String, Value)> {
    let mut found = Vec::new();
    nested(arguments, ARG, &mut found);
    found
}

fn nested(value: &Json, prefix: &str, found: &mut Vec<(String, Value)>) {
    let fields: Vec<(String, &Json)> = match value {
        Json::Object(fields) => fields
            .iter()
            .map(|(key, held)| (key.clone(), held))
            .collect(),
        Json::Array(items) => items
            .iter()
            .enumerate()
            .map(|(at, held)| (at.to_string(), held))
            .collect(),
        _ => return,
    };
    for (key, held) in fields {
        let path = format!("{prefix}.{key}");
        match held {
            Json::Object(_) => nested(held, &path, found),
            Json::Array(_) => {
                found.push((path.clone(), Value::Text(held.to_string())));
                nested(held, &path, found);
            }
            held => found.push((path, Value::Text(from_json(held)))),
        }
    }
}
