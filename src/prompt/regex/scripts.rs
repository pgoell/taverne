//! The regex scripts one turn runs, and what they make of a text:
//! `getRegexScripts`, `getRegexedString`, `runRegexScript` and
//! `filterString` in SillyTavern's
//! `public/scripts/extensions/regex/engine.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/regex/engine.js>).

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::Value;

use super::pattern::{Found, Pattern};
use super::replace;
use super::script::{Placement, Script, Substitute};
use crate::format::card::Card;
use crate::format::chat::Chat;
use crate::prompt::macros::context::Context;
use crate::prompt::macros::context::variables::Variables;
use crate::prompt::macros::engine::{evaluate, evaluate_with};
use crate::prompt::world_info::activation::{Activated, Active};
use crate::store::settings::file::Settings;

/// The most text, in bytes, one script may make of a text. A `g` script whose
/// replacement repeats the whole text per match would otherwise grow with the
/// square of the text's length. A script that reaches it leaves the text as
/// it was.
pub const MAX_OUTPUT_BYTES: usize = 1 << 23;

/// Where the scripts' lists and their permissions sit in `settings.json`.
const EXTENSION_SETTINGS: &str = "extension_settings";

/// The key a card or a preset keeps its scripts under in `extensions`.
const REGEX_SCRIPTS: &str = "regex_scripts";

/// The name the regex extension has in `disabledExtensions`.
const EXTENSION_NAME: &str = "regex";

/// What a turn's scripts are gathered from.
pub struct Sources<'a> {
    pub settings: &'a Settings,
    /// The character the chat is with, if any.
    pub character: Option<Character<'a>>,
    /// The preset the turn is built with, if any.
    pub preset: Option<Preset<'a>>,
}

/// A character whose card may carry scripts of its own.
pub struct Character<'a> {
    /// The card's file name, which `character_allowed_regex` lists.
    pub avatar: &'a str,
    pub card: &'a Card,
}

/// A preset that may carry scripts of its own.
pub struct Preset<'a> {
    /// The API the preset is for, as `preset_allowed_regex` keys it:
    /// `openai` for a chat completion preset, `textgenerationwebui` for a
    /// text completion one.
    pub api: &'a str,
    pub name: &'a str,
    /// The preset's `extensions` object.
    pub extensions: Option<&'a Value>,
}

/// Which copy of a text the scripts run over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// The text that is stored: a message as it is sent or received. Only
    /// the scripts that are neither prompt-only nor display-only run.
    Stored,
    /// The text as it goes into a prompt. Only prompt-only scripts run,
    /// because the stored text already went through the rest.
    Prompt,
}

/// One text the scripts run over, and where it stands.
#[derive(Clone, Copy, Debug)]
pub struct At<'a> {
    pub placement: Placement,
    pub stage: Stage,
    /// How many messages from the newest the text stands, if it stands in
    /// the chat.
    pub depth: Option<i64>,
    /// Whether the user is editing the text, which only scripts that run on
    /// edit see.
    pub edit: bool,
    /// The name `{{char}}` reads in the trim strings, when it is not the
    /// turn's character: the speaker of the message.
    pub character: Option<&'a str>,
}

/// Where bundled display scripts live when they are not allowed yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BundledKind {
    Preset,
    Card,
}

/// One bundled regex source (preset or character card) carrying enabled
/// display scripts that settings currently keep off.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnallowedDisplay {
    pub kind: BundledKind,
    pub api: Option<String>,
    pub name: String,
    pub count: usize,
}

fn listed(list: Option<&Value>, name: &str) -> bool {
    list.and_then(Value::as_array)
        .is_some_and(|items| items.iter().any(|item| item.as_str() == Some(name)))
}

fn extension_settings(settings: &Settings) -> &Value {
    settings.at(&[EXTENSION_SETTINGS]).unwrap_or(&Value::Null)
}

/// The scripts a turn runs, in the order they run: the global ones, then the
/// preset's, then the character's.
#[derive(Debug, Default)]
pub struct Scripts {
    scripts: Vec<Script>,
    compiled: Mutex<HashMap<String, Option<Arc<Pattern>>>>,
}

impl Scripts {
    /// The scripts that run as given, in order.
    #[must_use]
    pub fn new(scripts: Vec<Script>) -> Self {
        Self {
            scripts,
            compiled: Mutex::default(),
        }
    }

    /// Whether the regex extension is turned off in `disabledExtensions`.
    #[must_use]
    pub fn extension_disabled(settings: &Settings) -> bool {
        listed(
            extension_settings(settings).get("disabledExtensions"),
            EXTENSION_NAME,
        )
    }

    /// Whether bundled scripts for the preset `name` under `api` are allowed.
    #[must_use]
    pub fn preset_allowed(settings: &Settings, api: &str, name: &str) -> bool {
        let allowed = extension_settings(settings)
            .get("preset_allowed_regex")
            .and_then(|by_api| by_api.get(api));
        listed(allowed, name)
    }

    /// Whether bundled scripts for the card `avatar` (`<stem>.png`) are allowed.
    #[must_use]
    pub fn card_allowed(settings: &Settings, avatar: &str) -> bool {
        listed(
            extension_settings(settings).get("character_allowed_regex"),
            avatar,
        )
    }

    /// How many enabled display (`markdown_only`) scripts a stored
    /// `regex_scripts` list holds.
    #[must_use]
    pub fn display_count(raw: Option<&Value>) -> usize {
        Script::list(raw)
            .iter()
            .filter(|script| script.is_active_display())
            .count()
    }

    /// How many enabled display (`markdown_only`) scripts a preset's
    /// `extensions` object carries.
    #[must_use]
    pub fn preset_display_count(extensions: Option<&Value>) -> usize {
        Self::display_count(extensions.and_then(|found| found.get(REGEX_SCRIPTS)))
    }

    /// Bundled preset or card sources that carry enabled display scripts which
    /// `settings` currently keep off. Empty when the regex extension itself is
    /// disabled.
    #[must_use]
    pub fn unallowed_display(sources: &Sources<'_>) -> Vec<UnallowedDisplay> {
        if Self::extension_disabled(sources.settings) {
            return Vec::new();
        }
        let mut unallowed = Vec::new();
        if let Some(preset) = &sources.preset
            && !preset.name.is_empty()
            && !Self::preset_allowed(sources.settings, preset.api, preset.name)
        {
            let count = Self::preset_display_count(preset.extensions);
            if count > 0 {
                unallowed.push(UnallowedDisplay {
                    kind: BundledKind::Preset,
                    api: Some(preset.api.to_owned()),
                    name: preset.name.to_owned(),
                    count,
                });
            }
        }
        if let Some(character) = &sources.character
            && !Self::card_allowed(sources.settings, character.avatar)
        {
            let count = Self::display_count(character.card.extensions.unknown.get(REGEX_SCRIPTS));
            if count > 0 {
                unallowed.push(UnallowedDisplay {
                    kind: BundledKind::Card,
                    api: None,
                    name: character
                        .avatar
                        .strip_suffix(".png")
                        .unwrap_or(character.avatar)
                        .to_owned(),
                    count,
                });
            }
        }
        unallowed
    }

    /// The scripts `sources` allow. A character's scripts run only once its
    /// avatar is in `character_allowed_regex`, a preset's only once its name
    /// is in `preset_allowed_regex` under its API, and none at all while the
    /// regex extension is in `disabledExtensions`.
    #[must_use]
    pub fn gather(sources: &Sources<'_>) -> Self {
        if Self::extension_disabled(sources.settings) {
            return Self::default();
        }
        let mut scripts = Script::list(extension_settings(sources.settings).get(EXTENSION_NAME));
        if let Some(preset) = &sources.preset
            && Self::preset_allowed(sources.settings, preset.api, preset.name)
        {
            scripts.extend(Script::list(
                preset.extensions.and_then(|found| found.get(REGEX_SCRIPTS)),
            ));
        }
        if let Some(character) = &sources.character
            && Self::card_allowed(sources.settings, character.avatar)
        {
            scripts.extend(Script::list(
                character.card.extensions.unknown.get(REGEX_SCRIPTS),
            ));
        }
        Self::new(scripts)
    }

    /// The scripts, in the order they run.
    #[must_use]
    pub fn scripts(&self) -> &[Script] {
        &self.scripts
    }

    /// `text` after every script that runs `at` it, in order.
    ///
    /// A script runs when its placement lists `at.placement`, its stage
    /// matches, and `at.depth` lies within its bounds. A pattern JavaScript
    /// would refuse leaves the text as it was, and so does one whose search
    /// backtracks past [`STEP_LIMIT`](super::pattern::STEP_LIMIT).
    pub fn apply(
        &self,
        text: &str,
        at: &At<'_>,
        context: &Context,
        variables: &mut Variables,
    ) -> String {
        self.apply_with(text, at, context, variables, None)
    }

    /// `chat` as a prompt reads it, clamping depth bounds to `cache_depth`
    /// when set so messages never mutate once inside the cached prefix.
    #[must_use]
    pub fn prompt_chat<'a>(
        &self,
        chat: &'a Chat,
        continuing: bool,
        context: &Context,
        variables: &mut Variables,
    ) -> Cow<'a, Chat> {
        self.prompt_chat_with(chat, continuing, context, variables, None)
    }

    /// Same as [`Self::prompt_chat`], clamping depth bounds to `cache_depth`.
    #[must_use]
    pub fn prompt_chat_stabilized<'a>(
        &self,
        chat: &'a Chat,
        continuing: bool,
        context: &Context,
        variables: &mut Variables,
        cache_depth: usize,
    ) -> Cow<'a, Chat> {
        self.prompt_chat_with(chat, continuing, context, variables, Some(cache_depth))
    }

    fn prompt_chat_with<'a>(
        &self,
        chat: &'a Chat,
        continuing: bool,
        context: &Context,
        variables: &mut Variables,
        cache_depth: Option<usize>,
    ) -> Cow<'a, Chat> {
        if !self.scripts.iter().any(|script| script.prompt_only) {
            return Cow::Borrowed(chat);
        }
        let mut copy: Option<Chat> = None;
        let taken: Vec<usize> = (0..chat.len())
            .filter(|index| {
                chat.message(*index)
                    .is_some_and(|message| !message.hidden())
            })
            .collect();
        let newest =
            i64::try_from(taken.len()).unwrap_or(i64::MAX) - if continuing { 2 } else { 1 };
        for (position, index) in taken.into_iter().enumerate() {
            let Some(message) = chat.message(index) else {
                continue;
            };
            let at = At {
                placement: if message.speaker().is_user() {
                    Placement::UserInput
                } else {
                    Placement::AiOutput
                },
                stage: Stage::Prompt,
                depth: Some(newest - i64::try_from(position).unwrap_or(i64::MAX)),
                edit: false,
                character: None,
            };
            let text = self.apply_with(message.text(), &at, context, variables, cache_depth);
            if text != message.text() {
                let _ = copy.get_or_insert_with(|| chat.clone()).edit(index, &text);
            }
        }
        copy.map_or(Cow::Borrowed(chat), Cow::Owned)
    }

    fn apply_with(
        &self,
        text: &str,
        at: &At<'_>,
        context: &Context,
        variables: &mut Variables,
        cache_depth: Option<usize>,
    ) -> String {
        let mut out = text.to_owned();
        if out.is_empty() {
            return out;
        }
        for script in self
            .scripts
            .iter()
            .filter(|script| runs_with(script, at, cache_depth))
        {
            out = self.run(script, &out, at.character, context, variables);
        }
        out
    }

    /// `activated` as the prompt takes it: each entry's content through the
    /// prompt-only world info scripts, and an entry left empty dropped, as
    /// SillyTavern drops it. An entry at a depth runs at that depth; the
    /// others run at none.
    #[must_use]
    pub fn prompt_world_info(
        &self,
        activated: &Activated,
        context: &Context,
        variables: &mut Variables,
    ) -> Activated {
        let mut copy = activated.clone();
        let mut rewrite = |entries: &mut Vec<Active>, depth: Option<i64>| {
            let at = At {
                placement: Placement::WorldInfo,
                stage: Stage::Prompt,
                depth,
                edit: false,
                character: None,
            };
            for entry in entries.iter_mut() {
                entry.content = self.apply(&entry.content, &at, context, variables);
            }
            entries.retain(|entry| !entry.content.is_empty());
        };
        for entries in [
            &mut copy.before,
            &mut copy.after,
            &mut copy.an_top,
            &mut copy.an_bottom,
            &mut copy.em_top,
            &mut copy.em_bottom,
        ] {
            rewrite(entries, None);
        }
        for group in &mut copy.at_depth {
            rewrite(&mut group.entries, i64::try_from(group.depth).ok());
        }
        copy.at_depth.retain(|group| !group.entries.is_empty());
        for outlet in &mut copy.outlets {
            rewrite(&mut outlet.entries, None);
        }
        copy.outlets.retain(|outlet| !outlet.entries.is_empty());
        copy
    }

    /// `text` after `script` runs on it, whatever the script's placement,
    /// stage and depth say, which is what SillyTavern's `runRegexScript`
    /// does and what `/regex` runs one script by name with. `character`
    /// names whose message it is, for the scripts that run on one character
    /// alone.
    pub fn run(
        &self,
        script: &Script,
        text: &str,
        character: Option<&str>,
        context: &Context,
        variables: &mut Variables,
    ) -> String {
        if script.disabled || script.find.is_empty() || text.is_empty() {
            return text.to_owned();
        }
        let source = match script.substitute {
            Substitute::None => script.find.clone(),
            Substitute::Raw => evaluate(&script.find, context, variables),
            Substitute::Escaped => evaluate_with(&script.find, context, variables, &escape),
        };
        let Some(pattern) = self.compile(&source) else {
            return text.to_owned();
        };
        let found = match pattern.matches(text) {
            Ok(found) => found,
            Err(_) => {
                tracing::warn!(script = ?script.name, "a regex script ran past its step limit");
                return text.to_owned();
            }
        };
        if found.is_empty() {
            return text.to_owned();
        }
        replace_matches(
            script, text, &pattern, &found, character, context, variables,
        )
        .unwrap_or_else(|| {
            tracing::warn!(script = ?script.name, "a regex script wrote past its output limit");
            text.to_owned()
        })
    }

    fn compile(&self, source: &str) -> Option<Arc<Pattern>> {
        let mut compiled = self.compiled.lock().unwrap_or_else(PoisonError::into_inner);
        compiled
            .entry(source.to_owned())
            .or_insert_with(|| Pattern::parse(source).map(Arc::new))
            .clone()
    }
}

/// `text` with each of `found` replaced as `script` says, or `None` once the
/// result passes [`MAX_OUTPUT_BYTES`].
fn replace_matches(
    script: &Script,
    text: &str,
    pattern: &Pattern,
    found: &[Found<'_>],
    character: Option<&str>,
    context: &Context,
    variables: &mut Variables,
) -> Option<String> {
    let trim_context = character
        .filter(|_| !script.trim.is_empty())
        .map(|name| Context {
            char: name.to_owned(),
            ..context.clone()
        });
    let trim_context = trim_context.as_ref().unwrap_or(context);
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for one in found {
        let Some(whole) = one.captures.get(0) else {
            continue;
        };
        out.push_str(&text[last..whole.start()]);
        let replaced = {
            let mut trim = |value: &str| {
                script.trim.iter().fold(value.to_owned(), |kept, trim| {
                    kept.replace(&evaluate(trim, trim_context, variables), "")
                })
            };
            let budget = MAX_OUTPUT_BYTES.saturating_sub(out.len());
            replace::expand(&script.replace, one, text, pattern, budget, &mut trim)?
        };
        out.push_str(&evaluate(&replaced, context, variables));
        if out.len() > MAX_OUTPUT_BYTES {
            return None;
        }
        last = whole.end();
    }
    out.push_str(&text[last..]);
    Some(out)
}

/// Whether `script` runs `at` a text, clamping depth bounds to `cache_depth`
/// when set so messages do not change once inside the cached prefix.
fn runs_with(script: &Script, at: &At<'_>, cache_depth: Option<usize>) -> bool {
    let staged = match at.stage {
        Stage::Prompt => script.prompt_only,
        Stage::Stored => !script.markdown_only && !script.prompt_only,
    };
    if !staged || (at.edit && !script.run_on_edit) {
        return false;
    }
    if let Some(depth) = at.depth {
        let depth = depth as f64;
        let min_depth = script
            .min_depth
            .filter(|&min| min >= -1.0)
            .map(|min| cache_depth.map_or(min, |limit| min.min(limit as f64)));
        let max_depth = match (script.max_depth.filter(|&max| max >= 0.0), cache_depth) {
            (Some(_), Some(0)) => return false,
            (Some(max), Some(limit)) => Some(max.min((limit - 1) as f64)),
            (max, _) => max,
        };
        if let (Some(min), Some(max)) = (min_depth, max_depth)
            && min > max
        {
            return false;
        }
        if min_depth.is_some_and(|min| depth < min) || max_depth.is_some_and(|max| depth > max) {
            return false;
        }
    }
    script.placement.contains(&at.placement.number())
}

/// `sanitizeRegexMacro`: a macro's value with every character that means
/// something in a pattern escaped.
fn escape(value: String) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{b}' => out.push_str("\\v"),
            '\u{c}' => out.push_str("\\f"),
            '\0' => out.push_str("\\0"),
            '.' | '^' | '$' | '*' | '+' | '?' | '{' | '}' | '[' | ']' | '\\' | '/' | '|' | '('
            | ')' => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}
