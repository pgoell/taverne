//! The settings a text completion prompt is built with, read from the
//! `power_user` block and the top-level numbers of SillyTavern's
//! `settings.json`.

use serde_json::Value;

use crate::prompt::template::context::preset::{self, Preset, PresetError};
use crate::prompt::template::instruct::Instruct;
use crate::store::presets::sysprompt::Sysprompt;
use crate::store::settings::file::Settings;

/// Which turn the prompt asks the model for, SillyTavern's generation `type`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Kind {
    /// The character's next reply.
    #[default]
    Normal,
    /// More of the chat's last message, which the prompt ends in unfinished.
    Continue,
    /// The persona's next message, written for the person at the keyboard.
    Impersonate,
}

/// What happens to the example dialogue.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Examples {
    /// As many blocks as the context has room for once the chat is in, the
    /// oldest block first.
    #[default]
    Fit,
    /// Every block, whatever room it takes from the chat: `pin_examples`.
    Pinned,
    /// None, though the story string's `{{mesExamples}}` still holds them:
    /// `strip_examples`.
    Stripped,
}

/// Everything the builder and the clean-up read besides the turn itself.
#[derive(Clone, Debug)]
pub struct Options {
    /// The instruct template, `None` with instruct mode off.
    pub instruct: Option<Instruct>,
    /// The context template.
    pub context: preset::Settings,
    /// The system prompt, `None` when it is off.
    pub system_prompt: Option<Sysprompt>,
    /// Whether the card's own system prompt replaces the system prompt.
    pub prefer_character_prompt: bool,
    /// Whether the card's post-history instructions replace the system
    /// prompt's.
    pub prefer_character_jailbreak: bool,
    pub examples: Examples,
    /// Whether every run of newlines becomes one, in the prompt and the reply.
    pub collapse_newlines: bool,
    /// Whether the prompt ends in the character's name with instruct mode off.
    pub always_force_name2: bool,
    /// "Start reply with": the text the reply is made to begin with.
    pub user_prompt_bias: String,
    /// The user's own stop strings.
    pub custom_stops: Vec<String>,
    /// Whether macros in [`Self::custom_stops`] resolve.
    pub custom_stops_macro: bool,
    /// Whether the reply stops at its first newline.
    pub single_line: bool,
    /// Whether the reply is cut back to its last whole sentence.
    pub trim_sentences: bool,
    /// Whether the reply loses the whitespace at both ends.
    pub trim_spaces: bool,
    /// Whether a reply may start with the persona's name, which is otherwise
    /// taken as the model writing the persona's turn.
    pub allow_name1_display: bool,
    /// Whether a reply keeps the character's name in front of a line.
    pub allow_name2_display: bool,
    /// Whether a group reply keeps what it wrote past another member's name,
    /// which `cleanGroupMessage` otherwise cuts off.
    pub disable_group_trimming: bool,
    /// Tokens added to every count of the whole prompt, a margin for a
    /// tokenizer that counts differently from the model's.
    pub token_padding: usize,
    /// The model's context, in tokens.
    pub max_context: usize,
    /// The reply's length, in tokens, which the prompt leaves room for.
    pub reply_length: usize,
}

impl Options {
    /// Reads the options from `settings.json`. A key it lacks takes
    /// SillyTavern's default.
    pub fn read(settings: &Settings) -> Result<Self, PresetError> {
        let power = |key: &str| settings.at(&["power_user", key]);
        let flag =
            |key: &str, default: bool| power(key).and_then(Value::as_bool).unwrap_or(default);
        let enabled = |value: Option<&Value>| {
            value
                .and_then(|found| found.get("enabled"))
                .and_then(Value::as_bool)
                .unwrap_or(false)
        };
        let context = power("context")
            .cloned()
            .unwrap_or(Value::Object(Default::default()));
        let instruct = power("instruct").filter(|found| enabled(Some(found)));
        let system_prompt = power("sysprompt")
            .filter(|found| enabled(Some(found)))
            .and_then(Value::as_object);
        Ok(Self {
            instruct: instruct.map(Instruct::from_value),
            context: Preset::parse(&context.to_string())?.settings().clone(),
            system_prompt: system_prompt.map(Sysprompt::from_fields),
            prefer_character_prompt: flag("prefer_character_prompt", true),
            prefer_character_jailbreak: flag("prefer_character_jailbreak", true),
            examples: if flag("pin_examples", false) {
                Examples::Pinned
            } else if flag("strip_examples", false) {
                Examples::Stripped
            } else {
                Examples::Fit
            },
            collapse_newlines: flag("collapse_newlines", false),
            always_force_name2: flag("always_force_name2", true),
            user_prompt_bias: power("user_prompt_bias")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            custom_stops: custom_stops(power("custom_stopping_strings")),
            custom_stops_macro: flag("custom_stopping_strings_macro", true),
            single_line: flag("single_line", false),
            trim_sentences: flag("trim_sentences", false),
            trim_spaces: flag("trim_spaces", true),
            allow_name1_display: flag("allow_name1_display", false),
            allow_name2_display: flag("allow_name2_display", false),
            disable_group_trimming: flag("disable_group_trimming", false),
            token_padding: count(power("token_padding"), 64),
            max_context: count(settings.at(&["max_context"]), 4096),
            reply_length: count(settings.at(&["amount_gen"]), 80),
        })
    }

    /// The prompt's budget: the context less the reply, SillyTavern's
    /// `getMaxPromptTokens`.
    pub fn budget(&self) -> usize {
        self.max_context.saturating_sub(self.reply_length)
    }
}

/// `custom_stopping_strings`: a JSON array kept as text, of which only the
/// strings that are not empty count, as `getCustomStoppingStrings` reads it.
fn custom_stops(value: Option<&Value>) -> Vec<String> {
    let Some(text) = value.and_then(Value::as_str) else {
        return Vec::new();
    };
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(Value::as_str)
        .filter(|stop| !stop.is_empty())
        .map(str::to_owned)
        .collect()
}

fn count(value: Option<&Value>, default: usize) -> usize {
    value
        .and_then(Value::as_u64)
        .and_then(|found| usize::try_from(found).ok())
        .unwrap_or(default)
}
