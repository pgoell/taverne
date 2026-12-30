//! A request as the Gemini API takes it, built the way SillyTavern 1.19.0
//! builds one: `convertGooglePrompt` and `calculateGoogleBudgetTokens` of
//! `src/prompt-converters.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/prompt-converters.js>)
//! and `sendMakerSuiteRequest` of `src/endpoints/backends/chat-completions.js`.
//! <https://ai.google.dev/api/generate-content>

use std::collections::{HashMap, VecDeque};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value, json};

use crate::prompt::build::chat_completion::examples::{EXAMPLE_ASSISTANT, EXAMPLE_USER};
use crate::provider::backend::{Detail, Effort, Medium, Message, Request, Role};

fn pattern(text: &str) -> Regex {
    Regex::new(text).unwrap_or_else(|error| unreachable!("a fixed pattern parses: {error}"))
}

/// The models that take no sampler settings and turn down a prompt that ends
/// on a reply.
/// <https://ai.google.dev/gemini-api/docs/latest-model#api-changes-and-parameter-updates>
static NO_SAMPLING: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"gemini-3\.[67]-flash|gemini-3\.5-flash-lite"));
static THINKING_25: LazyLock<Regex> = LazyLock::new(|| pattern(r"^gemini-2\.5-(flash|pro)"));
static IMAGE: LazyLock<Regex> = LazyLock::new(|| pattern(r"-image(-preview)?$"));
static GEMINI_3_PRO: LazyLock<Regex> = LazyLock::new(|| pattern(r"gemini-3[.\d]*-pro"));
static GEMINI_3_FLASH: LazyLock<Regex> = LazyLock::new(|| pattern(r"gemini-3[.\d]*-flash"));
static THINKING_3: LazyLock<Regex> = LazyLock::new(|| pattern(r"^gemini-3[.\d]*-(flash|pro)"));

/// Gemini takes at most five stop strings, each of 1 to 16 characters.
const STOPS: usize = 5;
const STOP_LENGTH: usize = 16;

/// What a function call is sent back with when the thought signature it came
/// with is not kept, which Gemini 3 asks every function call for.
/// <https://ai.google.dev/gemini-api/docs/thought-signatures>
const SKIP_SIGNATURE: &str = "skip_thought_signature_validator";

/// What the thinking budget is reckoned from when the request names no reply
/// length.
const DEFAULT_MAX_TOKENS: u32 = 4096;

/// SillyTavern's `GEMINI_SAFETY`: every filter that can be turned off, off.
/// <https://ai.google.dev/gemini-api/docs/safety-settings>
const SAFETY: [&str; 5] = [
    "HARM_CATEGORY_HARASSMENT",
    "HARM_CATEGORY_HATE_SPEECH",
    "HARM_CATEGORY_SEXUALLY_EXPLICIT",
    "HARM_CATEGORY_DANGEROUS_CONTENT",
    "HARM_CATEGORY_CIVIC_INTEGRITY",
];

/// The `thinkingConfig` object for `model` with `request`, when the model
/// supports thinking and `request.reasoning` is present.
fn thinking_config(model: &str, request: &Request, max_tokens: u32) -> Option<Value> {
    let capable =
        (THINKING_25.is_match(model) && !IMAGE.is_match(model)) || THINKING_3.is_match(model);
    let reasoning = request.reasoning.filter(|_| capable)?;
    let mut thinking = Map::new();
    thinking.insert("includeThoughts".into(), json!(reasoning.include));
    match budget(model, max_tokens, reasoning.effort) {
        Some(Budget::Tokens(tokens)) => {
            thinking.insert("thinkingBudget".into(), json!(tokens));
        }
        Some(Budget::Level(level)) => {
            thinking.insert("thinkingLevel".into(), json!(level));
        }
        None => {}
    }
    Some(Value::Object(thinking))
}

/// Whether the Gemini request body turns thinking on for `model` with `request`.
pub(super) fn thinks_for(model: &str, request: &Request) -> bool {
    let max_tokens = request.sampling.max_tokens.unwrap_or(DEFAULT_MAX_TOKENS);
    thinking_config(model, request, max_tokens)
        .is_some_and(|config| config.get("thinkingBudget") != Some(&json!(0)))
}

/// The request body.
pub(super) fn body(request: &Request) -> Value {
    let model = request.model.as_str();
    let no_sampling = NO_SAMPLING.is_match(model);
    let system_prompt = !model.contains("gemma-3");
    let (system, contents) = convert(&request.messages, model, system_prompt, no_sampling);
    let sampling = &request.sampling;
    let mut config = Map::new();
    config.insert("candidateCount".into(), json!(1));
    let stops: Vec<&String> = sampling
        .stop
        .iter()
        .filter(|stop| (1..=STOP_LENGTH).contains(&stop.chars().count()))
        .take(STOPS)
        .collect();
    if !stops.is_empty() {
        config.insert("stopSequences".into(), json!(stops));
    }
    let mut put = |key: &str, value: Option<Value>| {
        if let Some(value) = value {
            config.insert(key.to_owned(), value);
        }
    };
    put("maxOutputTokens", sampling.max_tokens.map(Value::from));
    put("seed", sampling.seed.map(Value::from));
    if !no_sampling {
        put("temperature", sampling.temperature.map(Value::from));
        put("topP", sampling.top_p.map(Value::from));
        put("topK", sampling.top_k.filter(|k| *k > 0).map(Value::from));
    } else {
        config.remove("candidateCount");
    }
    let max_tokens = sampling.max_tokens.unwrap_or(DEFAULT_MAX_TOKENS);
    if let Some(thinking) = thinking_config(model, request, max_tokens) {
        config.insert("thinkingConfig".into(), thinking);
    }
    let mut body = Map::new();
    body.insert("contents".into(), Value::Array(contents));
    body.insert(
        "safetySettings".into(),
        Value::Array(
            SAFETY
                .iter()
                .map(|category| json!({ "category": category, "threshold": "OFF" }))
                .collect(),
        ),
    );
    body.insert("generationConfig".into(), Value::Object(config));
    if system_prompt && !system.is_empty() {
        let parts: Vec<Value> = system.iter().map(|text| json!({ "text": text })).collect();
        body.insert("systemInstruction".into(), json!({ "parts": parts }));
    }
    let tools = system_prompt.then(|| tools(request)).flatten();
    match tools {
        Some(declared) => {
            body.insert(
                "tools".into(),
                json!([{ "functionDeclarations": declared }]),
            );
            let mode = if request.may_call { "AUTO" } else { "NONE" };
            body.insert(
                "toolConfig".into(),
                json!({ "functionCallingConfig": { "mode": mode } }),
            );
        }
        None if request.web_search && system_prompt => {
            body.insert("tools".into(), json!([{ "google_search": {} }]));
        }
        None => {}
    }
    Value::Object(body)
}

/// The tools as function declarations, their schemas as JSON Schema.
/// <https://ai.google.dev/api/caching#FunctionDeclaration>
fn tools(request: &Request) -> Option<Vec<Value>> {
    (!request.tools.is_empty()).then(|| {
        request
            .tools
            .iter()
            .map(|tool| {
                let mut declared = json!({ "name": tool.name, "description": tool.description });
                let mut schema = tool.parameters.clone();
                if let Some(fields) = schema.as_object_mut() {
                    fields.remove("$schema");
                }
                let empty = schema["properties"]
                    .as_object()
                    .is_some_and(serde_json::Map::is_empty);
                if !empty && !schema.is_null() {
                    declared["parametersJsonSchema"] = schema;
                }
                declared
            })
            .collect()
    })
}

enum Budget {
    Tokens(i64),
    Level(&'static str),
}

/// `calculateGoogleBudgetTokens`. No effort asked is SillyTavern's `auto`,
/// and an effort of none its `min`.
fn budget(model: &str, max_tokens: u32, effort: Option<Effort>) -> Option<Budget> {
    let share = |share: f64| (f64::from(max_tokens) * share) as i64;
    if GEMINI_3_PRO.is_match(model) {
        return match effort? {
            Effort::High => Some(Budget::Level("high")),
            _ => Some(Budget::Level("low")),
        };
    }
    if GEMINI_3_FLASH.is_match(model) {
        return Some(Budget::Level(match effort? {
            Effort::None if model.contains("gemini-3.7-flash") => "low",
            Effort::None => "minimal",
            Effort::Low => "low",
            Effort::Medium => "medium",
            Effort::High => "high",
        }));
    }
    let Some(effort) = effort else {
        return Some(Budget::Tokens(-1));
    };
    let wanted = match effort {
        Effort::None => None,
        Effort::Low => Some(share(0.1)),
        Effort::Medium => Some(share(0.25)),
        Effort::High => Some(share(0.5)),
    };
    let tokens = if model.contains("flash-lite") {
        wanted.map_or(0, |tokens| tokens.clamp(512, 24_576))
    } else if model.contains("flash") {
        wanted.map_or(0, |tokens| tokens.min(24_576))
    } else if model.contains("pro") {
        wanted.unwrap_or(128).clamp(128, 32_768)
    } else {
        return None;
    };
    Some(Budget::Tokens(tokens))
}

/// The system texts the prompt opens with, and the contents after them with
/// one role to a turn.
fn convert(
    messages: &[Message],
    model: &str,
    system_prompt: bool,
    no_prefill: bool,
) -> (Vec<String>, Vec<Value>) {
    let mut system = Vec::new();
    let mut rest = messages;
    while system_prompt && rest.len() > 1 && rest[0].role == Role::System {
        system.push(rest[0].content.clone());
        rest = &rest[1..];
    }
    let gemini_3 = model.contains("gemini-3");
    let mut names: HashMap<&str, VecDeque<&str>> = HashMap::new();
    let mut contents: Vec<Value> = Vec::new();
    for (index, message) in rest.iter().enumerate() {
        let role = match message.role {
            Role::Assistant if !(no_prefill && index == rest.len() - 1) => "model",
            _ => "user",
        };
        let mut parts = Vec::new();
        if !message.tool_calls.is_empty() {
            if !message.content.is_empty() {
                parts.push(json!({ "text": named(message) }));
            }
            for call in &message.tool_calls {
                let args: Value = serde_json::from_str(&call.arguments)
                    .unwrap_or_else(|_| Value::String(call.arguments.clone()));
                let mut part = json!({ "functionCall": { "name": call.name, "args": args } });
                if gemini_3 {
                    part["thoughtSignature"] = json!(SKIP_SIGNATURE);
                }
                parts.push(part);
                names
                    .entry(call.id.as_str())
                    .or_default()
                    .push_back(call.name.as_str());
            }
        } else if let Some(id) = &message.tool_call_id {
            let name = names
                .get_mut(id.as_str())
                .and_then(VecDeque::pop_front)
                .unwrap_or("unknown");
            parts.push(json!({
                "functionResponse": {
                    "name": name,
                    "response": { "name": name, "content": message.content },
                },
            }));
        } else {
            parts.push(json!({ "text": named(message) }));
        }
        parts.extend(message.media.iter().map(|medium| inline(medium, gemini_3)));
        match contents.last_mut() {
            Some(last) if last["role"] == role => merge(last, parts),
            _ => contents.push(json!({ "role": role, "parts": parts })),
        }
    }
    (system, contents)
}

/// The text with the speaker's name before it, as the API has no field for
/// it. The example names name no one.
fn named(message: &Message) -> String {
    match message.name.as_deref() {
        Some(name)
            if ![EXAMPLE_USER, EXAMPLE_ASSISTANT].contains(&name)
                && !message.content.starts_with(&format!("{name}: ")) =>
        {
            format!("{name}: {}", message.content)
        }
        _ => message.content.clone(),
    }
}

/// Text goes into the turn's text, with a blank line between; anything else
/// is added after it.
fn merge(turn: &mut Value, parts: Vec<Value>) {
    let Some(held) = turn["parts"].as_array_mut() else {
        return;
    };
    for part in parts {
        match (
            part["text"].as_str(),
            held.iter_mut().find(|held| held["text"].is_string()),
        ) {
            (Some(text), Some(existing)) => {
                let joined = format!(
                    "{}\n\n{text}",
                    existing["text"].as_str().unwrap_or_default()
                );
                existing["text"] = json!(joined);
            }
            _ => held.push(part),
        }
    }
}

fn inline(medium: &Medium, gemini_3: bool) -> Value {
    let (mime, data, detail) = match medium {
        Medium::Image { url, detail } => {
            let (mime, data) = data_url(url, "image/png");
            (mime, data, *detail)
        }
        Medium::Video { url } => {
            let (mime, data) = data_url(url, "video/mp4");
            (mime, data, Detail::Auto)
        }
        Medium::Audio { data, format } => (format!("audio/{format}"), data.clone(), Detail::Auto),
    };
    let mut part = json!({ "inlineData": { "mimeType": mime, "data": data } });
    let level = match detail {
        Detail::Low => Some("MEDIA_RESOLUTION_LOW"),
        Detail::High => Some("MEDIA_RESOLUTION_HIGH"),
        Detail::Auto => None,
    };
    if gemini_3 && let Some(level) = level {
        part["mediaResolution"] = json!({ "level": level });
    }
    part
}

fn data_url(url: &str, fallback: &str) -> (String, String) {
    let (header, data) = url.split_once(',').unwrap_or(("", url));
    let mime = header
        .strip_prefix("data:")
        .and_then(|rest| rest.split(';').next())
        .filter(|mime| !mime.is_empty())
        .unwrap_or(fallback);
    (mime.to_owned(), data.to_owned())
}
