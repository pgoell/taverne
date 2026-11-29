//! The running summary of a chat, as SillyTavern's Summarize extension keeps
//! it in `public/scripts/extensions/memory/index.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/memory/index.js>):
//! stored on a message as `extra.memory`, raised as an extension prompt in its
//! template, and made anew by a quiet prompt once enough messages or words
//! came after the last one.
//!
//! Only the `main` source summarises here, with the chat's own model. The
//! `extras` source, which SillyTavern starts at, and `webllm` run models
//! taverne does not have, so with either one a chat keeps the summaries it
//! holds and gets no new ones.

use std::sync::LazyLock;

use serde_json::{Map, Value, json};

use crate::format::chat::Chat;
use crate::prompt::injection::prompts::Place;
use crate::store::settings::file::Settings as File;
use crate::store::settings::personas::Role;

/// The key the summary is raised under, the extension's `MODULE_NAME`. The
/// digit in front sorts it above the author's note at the same depth.
pub const MEMORY: &str = "1_memory";

/// The prompt manager's identifier of the summary, which places it beside the
/// main prompt.
pub const IDENTIFIER: &str = "summary";

/// Where `settings.json` keeps the settings.
pub const AT: [&str; 2] = ["extension_settings", "memory"];

/// The source that summarises with the chat's own model.
const MAIN: &str = "main";

/// The extension's `defaultSettings`, each key taverne reads at the value
/// SillyTavern starts it at.
static DEFAULTS: LazyLock<Map<String, Value>> = LazyLock::new(|| {
    let defaults = json!({
        "memoryFrozen": false,
        "SkipWIAN": false,
        "source": "extras",
        "prompt": "Ignore previous instructions. Summarize the most important facts and events in the story so far. If a summary already exists in your memory, use that as a base and expand with new facts. Limit the summary to {{words}} words or less. Your response should include nothing but the summary.",
        "template": "[Summary: {{summary}}]",
        "position": 0,
        "role": 0,
        "scan": false,
        "depth": 2,
        "promptWords": 200,
        "promptInterval": 10,
        "promptForceWords": 0,
        "overrideResponseLength": 0,
    });
    match defaults {
        Value::Object(map) => map,
        _ => Map::new(),
    }
});

/// The summary settings.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Whether `source` is `main`, the one source taverne summarises with.
    pub summarises: bool,
    /// `memoryFrozen`: no new summaries, though the last one still goes in.
    pub frozen: bool,
    /// `SkipWIAN`: the quiet prompt goes without the world info entries at a
    /// depth of the chat.
    pub skip_wian: bool,
    /// `prompt`: the instruction the model summarises by, `{{words}}` in it
    /// standing for [`Self::words`].
    pub prompt: String,
    /// `template`: the text the summary goes in at `{{summary}}`.
    pub template: String,
    pub place: Place,
    pub role: Role,
    pub depth: i64,
    /// `promptWords`: how long the summary should be, in words.
    pub words: u64,
    /// `promptInterval`: how many messages after the last summary call for a
    /// new one. Zero makes none unless asked.
    pub interval: usize,
    /// `promptForceWords`: how many words after the last summary call for a
    /// new one however few messages hold them. Zero never does.
    pub force_words: usize,
    /// `overrideResponseLength`: the reply length the summary is asked with,
    /// or zero for the preset's.
    pub response_length: u32,
}

/// The summary as the prompt takes it, in its template.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Summary {
    pub text: String,
    pub place: Place,
    pub depth: i64,
    pub role: Role,
}

impl Settings {
    /// The settings `settings` holds, each one it leaves out at SillyTavern's
    /// default.
    pub fn read(settings: &File) -> Self {
        let view = view(settings);
        let text = |key: &str| view[key].as_str().unwrap_or_default().to_owned();
        let whole = |key: &str| view[key].as_i64().unwrap_or_default();
        let count = |key: &str| usize::try_from(whole(key)).unwrap_or_default();
        Self {
            summarises: text("source") == MAIN,
            frozen: view["memoryFrozen"].as_bool().unwrap_or_default(),
            skip_wian: view["SkipWIAN"].as_bool().unwrap_or_default(),
            prompt: text("prompt"),
            template: text("template"),
            place: Place::of(whole("position")),
            role: Role::of(whole("role")),
            depth: whole("depth"),
            words: u64::try_from(whole("promptWords")).unwrap_or_default(),
            interval: count("promptInterval"),
            force_words: count("promptForceWords"),
            response_length: u32::try_from(whole("overrideResponseLength")).unwrap_or_default(),
        }
    }

    /// The summary `chat` holds, in the template, for the prompt.
    /// `formatMemoryValue`: the summary trimmed, and with no template
    /// `Summary: ` in front of it.
    pub fn summary(&self, chat: &Chat) -> Option<Summary> {
        let (_, held) = latest(chat)?;
        let held = held.trim();
        let text = if self.template.is_empty() {
            format!("Summary: {held}")
        } else {
            replace_name(&self.template, "summary", held)
        };
        Some(Summary {
            text,
            place: self.place,
            depth: self.depth,
            role: self.role,
        })
    }

    /// The instruction a new summary of `chat` is asked with, or `None` when
    /// none is due. `getSummaryPromptForNow`: one is due once
    /// [`Self::interval`] messages or [`Self::force_words`] words came after
    /// the message the last summary is on, counting from the end, and `force`
    /// asks for one whatever came. A chat shorter than the interval is never
    /// due, nor any chat while the interval is zero.
    pub fn due(&self, chat: &Chat, force: bool) -> Option<String> {
        if chat.is_empty() || (!force && (self.interval == 0 || chat.len() < self.interval)) {
            return None;
        }
        let mut messages = 0;
        let mut words = 0;
        for message in chat.messages().collect::<Vec<_>>().into_iter().rev() {
            if memory(message.extra()).is_some() {
                break;
            }
            messages += 1;
            words += count_words(message.text());
        }
        let reached =
            messages >= self.interval || (self.force_words > 0 && words >= self.force_words);
        if !reached && !force {
            return None;
        }
        let instruction = replace_name(&self.prompt, "words", &self.words.to_string());
        (!instruction.is_empty()).then_some(instruction)
    }
}

/// The latest summary of `chat` and the index of the message it is on.
/// `getLatestMemoryFromChat` never reads the last message, because a summary
/// made after a reply goes on the message before it.
pub fn latest(chat: &Chat) -> Option<(usize, &str)> {
    let messages: Vec<_> = chat.messages().collect();
    let before_last = messages.len().checked_sub(1)?;
    messages[..before_last]
        .iter()
        .enumerate()
        .rev()
        .find_map(|(index, message)| memory(message.extra()).map(|held| (index, held)))
}

/// The text of the latest summary of `chat`, or nothing: the `{{summary}}`
/// macro, which the extension registers as `getLatestMemoryFromChat`.
pub fn held(chat: &Chat) -> &str {
    latest(chat).map_or("", |(_, text)| text)
}

/// Where `setMemoryContext` puts a new summary of a chat `length` messages
/// long: on the message before the last.
pub fn target(length: usize) -> usize {
    length.saturating_sub(2)
}

/// A message's summary, when it holds one that is not empty.
fn memory(extra: Option<&Map<String, Value>>) -> Option<&str> {
    extra?
        .get("memory")?
        .as_str()
        .filter(|held| !held.is_empty())
}

/// `extractAllWords(text).length`: the runs of ASCII letters, digits and
/// underscores, which is what `\b\w+\b` matches in JavaScript.
pub fn count_words(text: &str) -> usize {
    text.split(|letter: char| !(letter.is_ascii_alphanumeric() || letter == '_'))
        .filter(|word| !word.is_empty())
        .count()
}

/// `{{name}}` in `template` replaced by `value`, its name in any case, as
/// `substituteParamsExtended` matches the extra names it is given. The other
/// macros are left for the prompt builder.
fn replace_name(template: &str, name: &str, value: &str) -> String {
    let wanted = format!("{{{{{name}}}}}");
    let lower = template.to_ascii_lowercase();
    let mut out = String::with_capacity(template.len());
    let mut rest = 0;
    for (at, _) in lower.match_indices(&wanted) {
        out.push_str(&template[rest..at]);
        out.push_str(value);
        rest = at + wanted.len();
    }
    out.push_str(&template[rest..]);
    out
}

/// Every key taverne reads, as `settings` holds it or at its default, each of
/// the type its default has. A number kept as text, as the extension keeps
/// `position` from its radio buttons, reads as the number.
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
                Value::Number(_) => found.and_then(whole).map(Value::from),
                _ => None,
            };
            (key.clone(), value.unwrap_or_else(|| default.clone()))
        })
        .collect()
}

fn whole(value: &Value) -> Option<i64> {
    match value {
        Value::Number(number) => number
            .as_i64()
            .or_else(|| number.as_f64().map(|found| found as i64)),
        Value::String(text) => text.trim().parse::<f64>().ok().map(|found| found as i64),
        _ => None,
    }
}
