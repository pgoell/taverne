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

use std::time::Duration;

use futures_util::StreamExt;
use serde_json::Value;

use super::dice;
use super::stored::Invocation;
use crate::provider::backend::{Tool, ToolCall};
use crate::store::settings::file::Settings;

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
    /// The dice tool and the endpoints `settings` lists. An entry without a
    /// name or a URL is passed over.
    pub fn read(settings: &Settings) -> Self {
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
        let mut defined = vec![dice];
        for endpoint in endpoints {
            if defined
                .iter()
                .all(|held| held.tool.name != endpoint.tool.name)
            {
                defined.push(endpoint);
            }
        }
        Self { defined }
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
            Some(defined) => run(&defined.runner, &call.arguments, seed).await,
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
}

async fn run(runner: &Runner, arguments: &str, seed: u64) -> Result<String, String> {
    let arguments: Value = if arguments.trim().is_empty() {
        Value::Object(serde_json::Map::new())
    } else {
        serde_json::from_str(arguments)
            .map_err(|error| format!("the arguments are not JSON: {error}"))?
    };
    match runner {
        Runner::Dice => dice::run(&arguments, seed),
        Runner::Endpoint(url) => post(url, &arguments).await,
    }
}

/// Posts the arguments to the endpoint and reads at most [`MAX_RESULT`] bytes
/// of its answer.
async fn post(url: &str, arguments: &Value) -> Result<String, String> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::Client::builder()
        .timeout(TIMEOUT)
        .build()
        .map_err(|error| error.to_string())?;
    let response = client
        .post(url)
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
