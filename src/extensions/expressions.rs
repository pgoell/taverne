//! What SillyTavern's `expressions` extension knows besides its sprite files:
//! the labels a reply can be classified as, the prompt the classifier is
//! asked with, and what its answer means. The names, the defaults and the
//! prompt are those of
//! `public/scripts/extensions/expressions/index.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/expressions/index.js>).

use std::sync::LazyLock;

use serde_json::{Map, Value, json};

use crate::store::settings::file::Settings as File;

/// `EXPRESSION_API.llm`: the classifier taverne runs, a quiet generation of
/// the chat. `local` and `extras` run a model inside SillyTavern's own
/// processes and `webllm` one in the browser, so taverne offers none of them.
pub const LLM: i64 = 2;

/// `EXPRESSION_API.none`: no classification, which is SillyTavern's default.
pub const NONE: i64 = 99;

/// SillyTavern's `DEFAULT_LLM_PROMPT`, where `{{labels}}` stands for the
/// labels the classifier may answer with.
pub const DEFAULT_PROMPT: &str = "Ignore previous instructions. Classify the emotion of the last message. Output just one word, e.g. \"joy\" or \"anger\". Choose only one of the following labels: {{labels}}";

/// SillyTavern's `DEFAULT_EXPRESSIONS`: the labels every character has,
/// whether it has a sprite for them or not.
pub const DEFAULT_LABELS: [&str; 28] = [
    "admiration",
    "amusement",
    "anger",
    "annoyance",
    "approval",
    "caring",
    "confusion",
    "curiosity",
    "desire",
    "disappointment",
    "disapproval",
    "disgust",
    "embarrassment",
    "excitement",
    "fear",
    "gratitude",
    "grief",
    "joy",
    "love",
    "nervousness",
    "optimism",
    "pride",
    "realization",
    "relief",
    "remorse",
    "sadness",
    "surprise",
    "neutral",
];

/// Where the settings sit in `settings.json`.
const AT: [&str; 2] = ["extension_settings", "expressions"];

/// Every key taverne reads, at the value SillyTavern's own default settings
/// and its `migrateSettings` leave it at.
static DEFAULTS: LazyLock<Map<String, Value>> = LazyLock::new(|| {
    let defaults = json!({
        "api": NONE,
        "llmPrompt": DEFAULT_PROMPT,
        "fallback_expression": "",
        "custom": [],
        "filterAvailable": false,
        "allowMultiple": true,
        "rerollIfSame": false,
    });
    match defaults {
        Value::Object(map) => map,
        _ => Map::new(),
    }
});

/// What `settings.json` holds under `extension_settings.expressions`, each
/// key it leaves out at SillyTavern's default.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Settings {
    /// `api`: which classifier the user picked, of `EXPRESSION_API`.
    pub api: i64,
    /// `llmPrompt`: the instruction the classifier answers.
    pub prompt: String,
    /// `fallback_expression`: the label an answer that names none falls back
    /// to, or empty for no sprite at all.
    pub fallback: String,
    /// `custom`: labels the user added to the 28 built-in ones.
    pub custom: Vec<String>,
    /// `filterAvailable`: whether the classifier may answer only with labels
    /// the character has a sprite for.
    pub filter_available: bool,
}

impl Settings {
    /// The expression settings `settings` holds.
    pub fn read(settings: &File) -> Self {
        let held = view(settings);
        let text = |key: &str| {
            held.get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        Self {
            api: held.get("api").and_then(Value::as_i64).unwrap_or(NONE),
            prompt: text("llmPrompt"),
            fallback: text("fallback_expression"),
            custom: held
                .get("custom")
                .and_then(Value::as_array)
                .map(|labels| labels.iter().filter_map(as_label).collect())
                .unwrap_or_default(),
            filter_available: held
                .get("filterAvailable")
                .and_then(Value::as_bool)
                .unwrap_or_default(),
        }
    }

    /// Whether the classifier taverne runs is the one switched on.
    pub fn classifies(&self) -> bool {
        self.api == LLM
    }

    /// The labels a classification may answer with: the 28 built-in ones and
    /// the user's own, held to the ones `held` has a sprite for when
    /// `filterAvailable` is on. A character with a sprite for none of them
    /// keeps the whole list, because a prompt that offers no label at all
    /// would have nothing to answer.
    pub fn labels(&self, held: &[String]) -> Vec<String> {
        let mut labels: Vec<String> = DEFAULT_LABELS
            .iter()
            .map(|&label| label.to_owned())
            .collect();
        for custom in &self.custom {
            if !labels.contains(custom) {
                labels.push(custom.clone());
            }
        }
        if !self.filter_available {
            return labels;
        }
        let narrowed: Vec<String> = labels
            .iter()
            .filter(|label| held.contains(label))
            .cloned()
            .collect();
        if narrowed.is_empty() {
            labels
        } else {
            narrowed
        }
    }

    /// The instruction the classifier is asked with: the prompt with
    /// `{{labels}}` filled by `labels`, each in quotation marks, as
    /// SillyTavern's `getLlmPrompt` writes it. The macros the prompt holds
    /// besides are filled where every other prompt's are, when the turn is
    /// built.
    pub fn instruction(&self, labels: &[String]) -> String {
        let named = labels
            .iter()
            .map(|label| format!("\"{label}\""))
            .collect::<Vec<_>>()
            .join(", ");
        self.prompt.replace("{{labels}}", &named)
    }

    /// The label the classifier's `answer` names, or the fallback where it
    /// names none, which is nothing at all when no fallback is set.
    pub fn classify(&self, answer: &str, labels: &[String]) -> Option<String> {
        found(answer, labels).or_else(|| {
            let fallback = self.fallback.trim();
            (!fallback.is_empty()).then(|| fallback.to_lowercase())
        })
    }
}

/// The label `answer` names: the whole answer when it is one, else the label
/// that comes first in it. SillyTavern searches the answer for a label by
/// edit distance first and falls back to the same search; taverne skips the
/// fuzzy round, so a misspelt label is a fallback rather than a guess.
fn found(answer: &str, labels: &[String]) -> Option<String> {
    let lower = answer.to_lowercase();
    let bare = lower.trim().trim_matches(|letter: char| {
        letter == '"' || letter == '\'' || letter == '.' || letter == '*'
    });
    if let Some(whole) = labels.iter().find(|label| *label == bare) {
        return Some(whole.clone());
    }
    labels
        .iter()
        .filter_map(|label| lower.find(label.as_str()).map(|at| (at, label)))
        .min_by_key(|(at, label)| (*at, usize::MAX - label.len()))
        .map(|(_, label)| label.clone())
}

fn as_label(value: &Value) -> Option<String> {
    let label = value.as_str()?.trim();
    (!label.is_empty()).then(|| label.to_lowercase())
}

/// Every key taverne reads, as `settings` holds it or at its default, each of
/// the type its default has: a value of another type reads as the default.
pub fn view(settings: &File) -> Map<String, Value> {
    static EMPTY: LazyLock<Map<String, Value>> = LazyLock::new(Map::new);
    let held = settings
        .at(&AT)
        .and_then(Value::as_object)
        .unwrap_or(&EMPTY);
    DEFAULTS
        .iter()
        .map(|(key, default)| {
            let found = held.get(key);
            let value = match default {
                Value::Bool(_) => found.filter(|value| value.is_boolean()).cloned(),
                Value::String(_) => found.filter(|value| value.is_string()).cloned(),
                Value::Number(_) => found
                    .and_then(|value| match value {
                        Value::Number(number) => number.as_i64(),
                        Value::String(text) => text.parse().ok(),
                        _ => None,
                    })
                    .map(Value::from),
                Value::Array(_) => found
                    .and_then(Value::as_array)
                    .map(|labels| labels.iter().filter_map(as_label).collect()),
                _ => None,
            };
            (key.clone(), value.unwrap_or_else(|| default.clone()))
        })
        .collect()
}

/// Writes the keys `changed` names into `settings` and leaves the rest, so
/// that a key taverne knows nothing about stays as SillyTavern wrote it.
pub fn change(settings: &mut File, changed: Map<String, Value>) {
    let mut held = settings
        .at(&AT)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    held.extend(changed);
    settings.set(&AT, Value::Object(held));
}
