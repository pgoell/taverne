//! The tools a reply may call. SillyTavern's extensions register tools in the
//! browser, which taverne has no room for, so taverne offers the dice tool it
//! builds in and every HTTP endpoint the settings list under
//! `extension_settings.taverne.tools`:
//!
//! ```json
//! {"name": "weather", "description": "...", "parameters": {"type": "object"},
//!  "url": "http://127.0.0.1:9000/weather", "displayName": "Weather"}
//! ```
//!
//! A call of an endpoint posts the arguments as JSON to its URL, and the body
//! of the answer is the result. A tool that fails answers the model with the
//! failure as its result, so the model can still answer.
//!
//! A script's `/tools-register` adds a third kind, whose action is a closure.
//! Those live in the script runtime, which this module reaches through
//! [`Action`] so that building a prompt needs to know nothing about running a
//! script.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;
use serde_json::Value;

use super::dice;
use super::stored::Invocation;
use crate::provider::backend::{Tool, ToolCall};
use crate::provider::http;
use crate::store::settings::file::Settings;

/// A tool something outside the settings offers, with the name the chat shows
/// for it.
#[derive(Clone, Debug)]
pub struct Offered {
    pub tool: Tool,
    pub display_name: String,
}

/// What a tool call answers, once it has an answer.
pub type Answer<'a> = Pin<Box<dyn Future<Output = Result<String, String>> + Send + 'a>>;

/// The tools a script registered, and running one.
pub trait Action: std::fmt::Debug + Send + Sync {
    /// The tools registered now, which the model is told of alongside the
    /// ones the settings list.
    fn offered(&self) -> Vec<Offered>;
    /// Runs the tool of that name over `arguments`, and answers what it wrote.
    fn run<'a>(&'a self, name: &'a str, arguments: &'a Value) -> Answer<'a>;
}

/// Where the settings list the endpoints.
const PATH: [&str; 3] = ["extension_settings", "taverne", "tools"];

/// How long an endpoint may take to answer.
const TIMEOUT: Duration = Duration::from_secs(30);

/// The most of an answer that goes back to the model, so that one endpoint
/// cannot fill the context.
const MAX_RESULT: usize = 64 * 1024;

/// What a call ran.
#[derive(Clone, Debug)]
enum Runner {
    Dice,
    Endpoint(String),
    Script,
}

#[derive(Clone, Debug)]
struct Defined {
    tool: Tool,
    display_name: String,
    runner: Runner,
}

/// The tools on offer.
#[derive(Clone, Debug, Default)]
pub struct Tools {
    defined: Vec<Defined>,
    action: Option<Arc<dyn Action>>,
    policy: http::Policy,
}

/// One call run.
#[derive(Clone, Debug)]
pub struct Ran {
    pub invocation: Invocation,
    /// Why the tool failed, when it did. The result says the same to the
    /// model.
    pub error: Option<String>,
}

impl Tools {
    /// The dice tool, the endpoints `settings` lists and the tools `action`
    /// says a script registered. An endpoint without a name or a URL is
    /// passed over.
    ///
    /// A later tool of a name an earlier one holds takes its place, as
    /// SillyTavern's `registerFunctionTool` overwrites the entry of that name
    /// and warns. So a script's tool stands in for an endpoint's or for the
    /// dice tool, which is the order [`Self::run`] and `/tools-invoke` look a
    /// name up in.
    pub fn read(settings: &Settings, action: Option<Arc<dyn Action>>) -> Self {
        let dice = Defined {
            tool: Tool {
                name: dice::NAME.to_owned(),
                description: dice::DESCRIPTION.to_owned(),
                parameters: dice::parameters(),
            },
            display_name: "Roll the dice".to_owned(),
            runner: Runner::Dice,
        };
        let endpoints = settings
            .at(&PATH)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|entry| {
                let name = entry["name"].as_str().filter(|name| !name.is_empty())?;
                let url = entry["url"].as_str().filter(|url| !url.is_empty())?;
                Some(Defined {
                    tool: Tool {
                        name: name.to_owned(),
                        description: entry["description"].as_str().unwrap_or_default().to_owned(),
                        parameters: match &entry["parameters"] {
                            Value::Null => serde_json::json!({"type": "object", "properties": {}}),
                            schema => schema.clone(),
                        },
                    },
                    display_name: entry["displayName"].as_str().unwrap_or(name).to_owned(),
                    runner: Runner::Endpoint(url.to_owned()),
                })
            });
        let scripted = action
            .iter()
            .flat_map(|action| action.offered())
            .map(|offered| Defined {
                tool: offered.tool,
                display_name: offered.display_name,
                runner: Runner::Script,
            });
        let mut defined = vec![dice];
        for found in endpoints.chain(scripted) {
            defined.retain(|held| held.tool.name != found.tool.name);
            defined.push(found);
        }
        Self {
            defined,
            action,
            policy: http::Policy::from_env(),
        }
    }

    /// The same tools, enforcing `policy` on HTTP endpoint calls.
    #[must_use]
    pub fn with_policy(mut self, policy: http::Policy) -> Self {
        self.policy = policy;
        self
    }

    /// The tools as SillyTavern's `toFunctionOpenAI` writes them, which is
    /// what `/tools-list` answers.
    pub fn listed(&self) -> Vec<Value> {
        self.defined
            .iter()
            .map(|defined| {
                serde_json::json!({
                    "type": "function",
                    "function": {
                        "name": defined.tool.name,
                        "description": defined.tool.description,
                        "parameters": defined.tool.parameters,
                    },
                })
            })
            .collect()
    }

    /// What the request tells the model of the tools.
    pub fn offered(&self) -> Vec<Tool> {
        self.defined
            .iter()
            .map(|defined| defined.tool.clone())
            .collect()
    }

    /// Runs `call`. `seed` is what the dice are drawn from.
    pub async fn run(&self, call: &ToolCall, seed: u64) -> Ran {
        let found = self
            .defined
            .iter()
            .find(|defined| defined.tool.name == call.name);
        let outcome = match found {
            None => Err(format!("no tool is named {}", call.name)),
            Some(defined) => {
                self.ran(&defined.runner, &call.name, &call.arguments, seed)
                    .await
            }
        };
        let invocation = |result: String| Invocation {
            id: call.id.clone(),
            display_name: found
                .map_or_else(|| call.name.clone(), |defined| defined.display_name.clone()),
            name: call.name.clone(),
            parameters: call.arguments.clone(),
            result,
        };
        match outcome {
            Ok(result) => Ran {
                invocation: invocation(result),
                error: None,
            },
            Err(error) => Ran {
                invocation: invocation(format!("Error: {error}")),
                error: Some(error),
            },
        }
    }

    async fn ran(
        &self,
        runner: &Runner,
        name: &str,
        arguments: &str,
        seed: u64,
    ) -> Result<String, String> {
        let arguments: Value = if arguments.trim().is_empty() {
            Value::Object(serde_json::Map::new())
        } else {
            serde_json::from_str(arguments)
                .map_err(|error| format!("the arguments are not JSON: {error}"))?
        };
        match runner {
            Runner::Dice => dice::run(&arguments, seed),
            Runner::Endpoint(url) => post(url, &arguments, self.policy).await,
            Runner::Script => match &self.action {
                Some(action) => action.run(name, &arguments).await,
                None => Err(format!("no tool is named {name}")),
            },
        }
    }
}

/// Posts the arguments to the endpoint and reads at most [`MAX_RESULT`] bytes
/// of its answer.
async fn post(url: &str, arguments: &Value, policy: http::Policy) -> Result<String, String> {
    let client = http::Client::builder(policy)
        .timeout(TIMEOUT)
        .build()
        .map_err(|error| error.to_string())?;
    let response = client
        .post(url)
        .map_err(|blocked| format!("the tool URL was blocked: {blocked}"))?
        .json(arguments)
        .send()
        .await
        .map_err(|error| format!("the tool did not answer: {error}"))?;
    let status = response.status();
    let mut body = Vec::new();
    let mut cut = false;
    let mut chunks = response.bytes_stream();
    while let Some(chunk) = chunks.next().await {
        let chunk = chunk.map_err(|error| format!("the tool's answer broke off: {error}"))?;
        body.extend_from_slice(&chunk);
        if body.len() > MAX_RESULT {
            body.truncate(MAX_RESULT);
            cut = true;
            break;
        }
    }
    let mut text = String::from_utf8_lossy(&body).into_owned();
    if cut {
        text.push_str("\n[cut at 64 KiB]");
    }
    if status.is_success() {
        Ok(text)
    } else {
        Err(format!("the tool answered {status}: {text}"))
    }
}
