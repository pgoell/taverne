//! One regex script as SillyTavern stores it: `RegexScriptData` in
//! `public/scripts/char-data.js`, kept in `settings.json`, in a card's
//! `extensions.regex_scripts` and in a preset's.
//!
//! SillyTavern reads each field with JavaScript's loose rules, so a field of
//! the wrong type is read as JavaScript would read it rather than refused.

use serde_json::Value;

use crate::format::chat::is_truthy;

/// Where a text the scripts run over comes from: `regex_placement` in
/// SillyTavern's `public/scripts/extensions/regex/engine.js`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    /// What the user writes.
    UserInput,
    /// What the model answers, and the character's greetings.
    AiOutput,
    /// A message a slash command adds as the narrator.
    SlashCommand,
    /// A world info entry's content.
    WorldInfo,
    /// The reasoning a model gave before its answer.
    Reasoning,
}

impl Placement {
    /// The number SillyTavern stores for it.
    #[must_use]
    pub fn number(self) -> i64 {
        match self {
            Self::UserInput => 1,
            Self::AiOutput => 2,
            Self::SlashCommand => 3,
            Self::WorldInfo => 5,
            Self::Reasoning => 6,
        }
    }
}

/// How the find pattern's macros are resolved before it is compiled:
/// `substitute_find_regex`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Substitute {
    /// Not at all.
    None,
    /// As they are.
    Raw,
    /// With each value's regex syntax escaped, so a name matches itself.
    Escaped,
}

/// One script.
#[derive(Clone, Debug, PartialEq)]
pub struct Script {
    pub id: String,
    pub name: String,
    /// The pattern, as `/body/flags` or as a bare body.
    pub find: String,
    /// What a match becomes: `$1`, `$<name>` and `{{match}}` stand for what
    /// was matched, and macros are resolved after them.
    pub replace: String,
    /// Strings taken out of each group before it goes into the replacement.
    pub trim: Vec<String>,
    /// The places it runs at, as stored. A number SillyTavern no longer uses
    /// stays, and matches no place.
    pub placement: Vec<i64>,
    pub disabled: bool,
    /// Whether it only changes how a message is shown, which the frontend
    /// does.
    pub markdown_only: bool,
    /// Whether it only changes the prompt, leaving the chat as it is.
    pub prompt_only: bool,
    /// Whether it runs when the user edits a message.
    pub run_on_edit: bool,
    pub substitute: Substitute,
    /// The shallowest message it runs on, counted from the newest, which is
    /// 0. Only a value of -1 or more counts.
    pub min_depth: Option<f64>,
    /// The deepest message it runs on. Only a value of 0 or more counts.
    pub max_depth: Option<f64>,
}

impl Script {
    /// The script `raw` holds. A missing field takes the value JavaScript
    /// would read from `undefined`.
    #[must_use]
    pub fn from_value(raw: &Value) -> Self {
        let field = |key: &str| raw.get(key).unwrap_or(&Value::Null);
        let text = |key: &str| field(key).as_str().unwrap_or_default().to_owned();
        let flag = |key: &str| is_truthy(field(key));
        Self {
            id: text("id"),
            name: text("scriptName"),
            find: text("findRegex"),
            replace: text("replaceString"),
            trim: field("trimStrings")
                .as_array()
                .map(|items| items.iter().map(js_string).collect())
                .unwrap_or_default(),
            placement: field("placement")
                .as_array()
                .map(|items| items.iter().filter_map(Value::as_i64).collect())
                .unwrap_or_default(),
            disabled: flag("disabled"),
            markdown_only: flag("markdownOnly"),
            prompt_only: flag("promptOnly"),
            run_on_edit: flag("runOnEdit"),
            substitute: match js_number(field("substituteRegex")) {
                Some(1.0) => Substitute::Raw,
                Some(2.0) => Substitute::Escaped,
                _ => Substitute::None,
            },
            min_depth: depth(field("minDepth")),
            max_depth: depth(field("maxDepth")),
        }
    }

    /// The scripts in a stored list, which is empty unless it is an array.
    #[must_use]
    pub fn list(raw: Option<&Value>) -> Vec<Self> {
        raw.and_then(Value::as_array)
            .map(|items| items.iter().map(Self::from_value).collect())
            .unwrap_or_default()
    }

    /// Whether this script is enabled and changes only how a message is shown.
    #[must_use]
    pub fn is_active_display(&self) -> bool {
        self.markdown_only && !self.disabled
    }
}

/// A depth bound, which SillyTavern skips when it is `null` or not a number.
fn depth(value: &Value) -> Option<f64> {
    if value.is_null() {
        return None;
    }
    js_number(value)
}

/// `Number(value)`, or `None` for `NaN`.
fn js_number(value: &Value) -> Option<f64> {
    let number = match value {
        Value::Null => 0.0,
        Value::Bool(flag) => f64::from(u8::from(*flag)),
        Value::Number(number) => number.as_f64()?,
        Value::String(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                0.0
            } else {
                trimmed.parse().ok()?
            }
        }
        Value::Array(_) | Value::Object(_) => return None,
    };
    (!number.is_nan()).then_some(number)
}

/// `String(value)` for a trim string.
fn js_string(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}
